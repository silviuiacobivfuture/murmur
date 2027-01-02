//! What decides who has access: machines, devices, the page itself, the PIN and
//! the storage limits. A device that is signed in writes messages and answers approvals
//! without the PIN, but for these the daemon asks for it here as well.
//! Otherwise a lost phone could sign out all others or lock the Human out.

use std::time::Duration;

use murmur_core::Label;
use murmur_proto::{FileLimits, Limits, LoginAsk, NetChange, Reply, Request, Secret, Status};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::{Deserialize, Serialize};

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    https::Scheme,
    log::Logs,
    phones::Paired,
    respond::{Response, done, json},
    unlocked::{Unlocked, ask, connect},
};

pub(crate) const PATIENCE: Duration = Duration::from_secs(20);
/// The computer may have to connect to another network.
const SWITCHING: Duration = Duration::from_secs(50);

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
    /// Missing from a page that an older version served.
    #[serde(default)]
    password: Option<Secret>,
    /// The murmur password replaces the PIN of now.
    #[serde(default)]
    forgot: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Remove {
    machine: Label,
    /// Each time, since whoever holds the phone could send everybody away.
    #[serde(default)]
    password: Option<Secret>,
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

/// The daemon checks the murmur password itself, so no PIN is needed.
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

impl From<Remove> for (Request, Option<Secret>) {
    fn from(Remove { machine, password }: Remove) -> Self {
        (Request::RemoveMachine { machine }, password)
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

/// The PIN of each room, and what needs it.
#[derive(Default)]
pub(crate) struct Owners {
    pub unlocked: Unlocked,
    pub logs: Logs,
}

impl Owners {
    pub async fn unlock(
        &self,
        daemon: &Daemon,
        body: &[u8],
        paired: &Paired,
    ) -> Result<Response, WebError> {
        let Unlock { pin } = parse(body)?;
        self.unlocked.give(pin, daemon, paired).await?;
        Ok(done())
    }

    pub fn lock(
        &self,
        daemon: &Daemon,
        body: &[u8],
        paired: &Paired,
    ) -> Result<Response, WebError> {
        let Nothing {} = parse(body)?;
        self.unlocked.forget(daemon, paired);
        Ok(done())
    }

    pub async fn set_pin(
        &self,
        daemon: &Daemon,
        body: &[u8],
        paired: &Paired,
    ) -> Result<Response, WebError> {
        let SetPin {
            current,
            new,
            password,
            forgot,
        } = parse(body)?;
        let status = daemon.status().await?;
        if !status.pin_set {
            // Whoever chooses the first PIN can then act as the Human. In a
            // room of their own, the password undoes that. In another one
            // nothing would, and the PIN alone lets further machines in.
            let shown = status.rooms.iter().find(|one| one.is_shown);
            if shown.is_some_and(|shown| !shown.is_own) {
                return Err(WebError::FirstPin);
            }
            self.check_page(daemon, &status, paired).await?;
        }
        let request = match (forgot, password) {
            // The daemon checks the password, and limits the attempts.
            (true, Some(password)) => Request::ResetPin {
                password,
                new: new.clone(),
            },
            (_, password) => Request::SetPin {
                current,
                new: new.clone(),
                password,
            },
        };
        ask(&mut connect(daemon).await?, &request, PATIENCE).await?;
        self.unlocked.forget(daemon, paired);
        if let Some(pin) = new {
            // Whoever just chose the PIN does not have to type it again. If
            // this fails it is only asked for once more.
            let _ = self.unlocked.give(pin, daemon, paired).await;
        }
        Ok(done())
    }

    /// All rooms share the page, which belongs to one of them. So what the
    /// daemon itself does not protect needs the PIN of that one, whichever
    /// room is meant. The PIN of another one is no way around it.
    pub async fn check_page(
        &self,
        daemon: &Daemon,
        status: &Status,
        paired: &Paired,
    ) -> Result<(), WebError> {
        let home = status.rooms.iter().find(|one| one.has_page);
        let Some(home) = home.filter(|one| !one.is_shown) else {
            return match status.pin_set && daemon.open.is_none() {
                true => Err(WebError::Locked),
                false => Ok(()),
            };
        };
        let there = Daemon {
            room: Some(home.id.clone()),
            open: None,
            ..daemon.clone()
        };
        if there.status().await?.pin_set && self.unlocked.find(&there, paired).is_none() {
            return Err(WebError::Elsewhere(home.name.clone()));
        }
        Ok(())
    }

    /// Reads a request of type `T` and asks for it as the Human.
    pub async fn forward<T>(&self, daemon: &Daemon, body: &[u8]) -> Result<Response, WebError>
    where
        T: serde::de::DeserializeOwned + Into<Request>,
    {
        self.done(daemon, &parse::<T>(body)?.into()).await
    }

    /// The same for a request that was read already.
    pub async fn done(&self, daemon: &Daemon, request: &Request) -> Result<Response, WebError> {
        match self.ask(daemon, request).await? {
            Reply::Done | Reply::Enabled { .. } => Ok(done()),
            reply @ Reply::ChangeWaits { .. } => json(&reply),
            _ => Err(unexpected()),
        }
    }

    /// The same with the murmur password, which the daemon checks. It counts for this
    /// request only, so both go on a connection of their own.
    pub async fn with_password<T>(
        &self,
        daemon: &Daemon,
        body: &[u8],
        patience: Duration,
    ) -> Result<Response, WebError>
    where
        T: serde::de::DeserializeOwned + Into<(Request, Option<Secret>)>,
    {
        let (request, password) = parse::<T>(body)?.into();
        let mut client = connect(daemon).await?;
        if let Some(password) = password {
            let once = true;
            let typed = Request::Login(LoginAsk::In { password, once });
            ask(&mut client, &typed, PATIENCE).await?;
        }
        match ask(&mut client, &request, patience).await? {
            Reply::Done => Ok(done()),
            _ => Err(unexpected()),
        }
    }

    pub async fn change_nets(&self, daemon: &Daemon, body: &[u8]) -> Result<Response, WebError> {
        let ChangeNets { change, password } = parse(body)?;
        let request = Request::ChangeNets { change, password };
        ask(&mut connect(daemon).await?, &request, SWITCHING).await?;
        Ok(done())
    }

    /// Asks where the PIN was given. Without a PIN in the room it is allowed
    /// anywhere.
    pub async fn ask(&self, daemon: &Daemon, request: &Request) -> Result<Reply, WebError> {
        self.ask_within(daemon, request, PATIENCE).await
    }

    pub async fn ask_within(
        &self,
        daemon: &Daemon,
        request: &Request,
        patience: Duration,
    ) -> Result<Reply, WebError> {
        match &daemon.open {
            Some(open) => open.ask(request, patience).await,
            None => ask(&mut connect(daemon).await?, request, patience).await,
        }
    }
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

/// The address of the page, also as the picture that the camera of a phone reads. It is no
/// secret: whoever opens it has to sign in.
pub(crate) fn address(scheme: Scheme, host: &str) -> Result<Response, WebError> {
    #[derive(Serialize)]
    struct Address {
        url: String,
        /// One text for each line, with a 1 for every dark square.
        code: Option<Vec<String>>,
    }
    let url = format!("{}{host}/", scheme.prefix());
    json(&Address {
        code: picture(&url),
        url,
    })
}

fn picture(url: &str) -> Option<Vec<String>> {
    let code = QrCode::encode_text(url, QrCodeEcc::Medium).ok()?;
    let line = |y| {
        let dark = (0..code.size()).map(|x| code.get_module(x, y));
        dark.map(|dark| if dark { '1' } else { '0' }).collect()
    };
    Some((0..code.size()).map(line).collect())
}
