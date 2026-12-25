//! What decides who has access: machines, phones, the page itself, the PIN and
//! the storage limits. A paired phone writes messages and answers approvals
//! without the PIN, but for these the daemon asks for it here as well.
//! Otherwise a lost phone could pair others or lock the Human out.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_core::Label;
use murmur_proto::{FileLimits, Limits, NetChange, Reply, Request, Secret};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::{Deserialize, Serialize};
use tokio::{sync::Mutex as AsyncMutex, sync::watch, time::Instant};

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    phones::Paired,
    respond::{Response, done, json},
};

const PATIENCE: Duration = Duration::from_secs(20);
/// The computer may have to connect to another network.
const SWITCHING: Duration = Duration::from_secs(50);
/// As in the window.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// A connection on which the PIN was given. The PIN itself is not kept.
struct Unlocked {
    client: Arc<AsyncMutex<Client>>,
    used: Instant,
    revoked: watch::Receiver<()>,
}

pub(crate) struct Owners {
    socket: PathBuf,
    /// At most one for each phone.
    unlocked: Mutex<HashMap<Label, Unlocked>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unlock {
    pin: Secret,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetPin {
    current: Option<Secret>,
    new: Option<Secret>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Remove {
    machine: Label,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Revoke {
    phone: Label,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetPage {
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetLimits {
    messages: Option<u32>,
    clips: Option<u32>,
    bytes: Option<u64>,
}

/// For files from other machines.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetSpace {
    space: u64,
    automatic: u64,
}

/// The daemon checks the session password itself, so no PIN is needed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeNets {
    change: NetChange,
    password: Secret,
}

impl From<SetSpace> for Request {
    fn from(SetSpace { space, automatic }: SetSpace) -> Self {
        Self::SetFileLimits {
            limits: FileLimits { space, automatic },
        }
    }
}

impl From<Remove> for Request {
    fn from(Remove { machine }: Remove) -> Self {
        Self::RemoveMachine { machine }
    }
}

impl From<Revoke> for Request {
    fn from(Revoke { phone }: Revoke) -> Self {
        Self::RevokePhone { phone }
    }
}

impl From<SetPage> for Request {
    fn from(SetPage { enabled }: SetPage) -> Self {
        Self::SetWeb { enabled }
    }
}

impl From<SetLimits> for Request {
    fn from(limits: SetLimits) -> Self {
        Self::SetLimits {
            limits: Limits {
                messages: limits.messages,
                clips: limits.clips,
                bytes: limits.bytes,
            },
        }
    }
}

/// A pairing code, also as the picture that a phone scans.
#[derive(Serialize)]
struct Pairing {
    url: String,
    expires: u64,
    /// One text for each line, with a 1 for every dark square.
    code: Option<Vec<String>>,
}

impl Owners {
    pub fn new(socket: PathBuf) -> Self {
        Self {
            socket,
            unlocked: Mutex::default(),
        }
    }

    /// Whether this phone's requests here work without asking for the PIN.
    pub fn is_unlocked(&self, paired: &Paired) -> bool {
        self.clean();
        self.open(paired).is_some()
    }

    pub async fn unlock(&self, body: &[u8], paired: &Paired) -> Result<Response, WebError> {
        let Unlock { pin } = parse(body)?;
        self.give(pin, paired).await?;
        Ok(done())
    }

    pub fn lock(&self, body: &[u8], paired: &Paired) -> Result<Response, WebError> {
        let Nothing {} = parse(body)?;
        self.all().remove(&paired.name);
        Ok(done())
    }

    pub async fn set_pin(&self, body: &[u8], paired: &Paired) -> Result<Response, WebError> {
        let SetPin { current, new } = parse(body)?;
        let request = Request::SetPin {
            current,
            new: new.clone(),
        };
        let mut client = Client::connect(&self.socket).await?;
        ask(&mut client, &request).await?;
        self.all().remove(&paired.name);
        if let Some(pin) = new {
            // Whoever just chose the PIN does not have to type it again. If
            // this fails it is only asked for once more.
            let _ = self.give(pin, paired).await;
        }
        Ok(done())
    }

    /// Reads a request of type `T` and asks for it as the Human.
    pub async fn forward<T>(&self, body: &[u8], paired: &Paired) -> Result<Response, WebError>
    where
        T: serde::de::DeserializeOwned + Into<Request>,
    {
        match self.ask(&parse::<T>(body)?.into(), paired).await? {
            Reply::Done => Ok(done()),
            _ => Err(unexpected()),
        }
    }

    pub async fn pair(&self, body: &[u8], paired: &Paired) -> Result<Response, WebError> {
        let Nothing {} = parse(body)?;
        match self.ask(&Request::PairPhone, paired).await? {
            Reply::PairCode { url, expires } => json(&Pairing {
                code: picture(&url),
                url,
                expires,
            }),
            _ => Err(unexpected()),
        }
    }

    pub async fn change_nets(&self, body: &[u8]) -> Result<Response, WebError> {
        let ChangeNets { change, password } = parse(body)?;
        let request = Request::ChangeNets { change, password };
        let mut client = Client::connect(&self.socket).await?;
        let reply = tokio::time::timeout(SWITCHING, client.request(&request)).await;
        reply.map_err(|_| WebError::TooSlow)??;
        Ok(done())
    }

    /// Closes connections that were not used for a while, and those of phones
    /// that were revoked.
    pub fn clean(&self) {
        self.all().retain(|_, unlocked| {
            unlocked.used.elapsed() < IDLE && unlocked.revoked.has_changed().is_ok()
        });
    }

    async fn give(&self, pin: Secret, paired: &Paired) -> Result<(), WebError> {
        let mut client = Client::connect(&self.socket).await?;
        ask(&mut client, &Request::Unlock { pin }).await?;
        let unlocked = Unlocked {
            client: Arc::new(AsyncMutex::new(client)),
            used: Instant::now(),
            revoked: paired.revoked.clone(),
        };
        self.all().insert(paired.name.clone(), unlocked);
        Ok(())
    }

    async fn ask(&self, request: &Request, paired: &Paired) -> Result<Reply, WebError> {
        self.clean();
        let Some(client) = self.open(paired) else {
            // Without a PIN in this session, this is allowed.
            let mut client = Client::connect(&self.socket).await?;
            return ask(&mut client, request).await;
        };
        let result = ask(&mut *client.lock().await, request).await;
        let still_open = match &result {
            // The PIN was changed elsewhere.
            Err(WebError::Daemon(ClientError::Refused(failure))) => {
                failure.code != "control.locked"
            }
            // The connection is lost or out of step, and its unlocking with it.
            Err(_) => false,
            Ok(_) => true,
        };
        let mut all = self.all();
        if !still_open {
            all.remove(&paired.name);
        } else if let Some(unlocked) = all.get_mut(&paired.name) {
            unlocked.used = Instant::now();
        }
        result
    }

    /// Another phone may have the name of a revoked one, but not its access.
    fn open(&self, paired: &Paired) -> Option<Arc<AsyncMutex<Client>>> {
        let all = self.all();
        let unlocked = all.get(&paired.name)?;
        let same = unlocked.revoked.same_channel(&paired.revoked);
        same.then(|| unlocked.client.clone())
    }

    fn all(&self) -> MutexGuard<'_, HashMap<Label, Unlocked>> {
        self.unlocked.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

async fn ask(client: &mut Client, request: &Request) -> Result<Reply, WebError> {
    let reply = tokio::time::timeout(PATIENCE, client.request(request)).await;
    Ok(reply.map_err(|_| WebError::TooSlow)??)
}

pub(crate) async fn storage(daemon: &Daemon) -> Result<Response, WebError> {
    match daemon.ask(&Request::Storage).await? {
        Reply::Storage(storage) => json(&storage),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn nets(daemon: &Daemon) -> Result<Response, WebError> {
    match daemon.ask(&Request::Nets).await? {
        Reply::Nets(nets) => json(&nets),
        _ => Err(unexpected()),
    }
}

fn picture(url: &str) -> Option<Vec<String>> {
    let code = QrCode::encode_text(url, QrCodeEcc::Medium).ok()?;
    let line = |y| {
        let dark = (0..code.size()).map(|x| code.get_module(x, y));
        dark.map(|dark| if dark { '1' } else { '0' }).collect()
    };
    Some((0..code.size()).map(line).collect())
}
