//! Which daemon the window talks to, and which of its rooms is meant.

use std::{
    fmt,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_proto::{LoginAsk, LoginReply, Reply, Request, Secret, ShareAsk, Status};
use tokio::time::timeout;

const ANSWER: Duration = Duration::from_secs(60);
/// Requests that read or write whole files take longer.
const GUEST_ANSWER: Duration = Duration::from_secs(80);
const FILE_ANSWER: Duration = Duration::from_secs(30 * 60);
/// The code of the answer when this machine is not in the room any more.
const UNKNOWN: &str = "room.unknown";

type Tell = Arc<dyn Fn(&Secret) + Send + Sync>;

/// Keeps the window logged in. Only this process knows it, and whoever opens the next
/// window for the Human, through `tell`.
#[derive(Clone, Default)]
pub struct Key {
    held: Arc<Mutex<Option<Secret>>>,
    tell: Option<Tell>,
}

impl Key {
    pub fn new(held: Option<Secret>, tell: impl Fn(&Secret) + Send + Sync + 'static) -> Self {
        Self {
            held: Arc::new(Mutex::new(held)),
            tell: Some(Arc::new(tell)),
        }
    }

    fn get(&self) -> Option<Secret> {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.clone()
    }

    fn keep(&self, key: Secret) {
        if let Some(tell) = &self.tell {
            tell(&key);
        }
        *self.held.lock().unwrap_or_else(PoisonError::into_inner) = Some(key);
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

/// Every connection says first which room it means, so that nothing the Human
/// does can end up in another one.
pub struct Target {
    socket: PathBuf,
    /// The ID. Empty until the daemon has said which one it shows by itself.
    room: OnceLock<String>,
    key: Key,
}

impl Target {
    pub fn new(socket: PathBuf, room: Option<String>, key: Key) -> Self {
        Self {
            socket,
            room: room.map_or_else(OnceLock::new, OnceLock::from),
            key,
        }
    }

    /// The same daemon and login, for another room.
    pub fn beside(&self, room: String) -> Self {
        Self::new(self.socket.clone(), Some(room), self.key.clone())
    }

    /// Stays with the room that is shown, also if another one becomes the
    /// usual one later.
    pub fn stay(&self, status: &Status) {
        if let Some(shown) = status.rooms.iter().find(|room| room.is_shown) {
            self.room.get_or_init(|| shown.id.clone());
        }
    }

    pub async fn connect(&self) -> Result<Client, ClientError> {
        let mut client = timeout(ANSWER, Client::connect(&self.socket))
            .await
            .map_err(|_| silent(ANSWER))??;
        if let Some(room) = self.room.get() {
            let room = room.clone();
            on(&mut client, &Request::Select { room }).await?;
        }
        if let Some(key) = self.key.get() {
            on(&mut client, &Request::Login(LoginAsk::Use { key })).await?;
        }
        Ok(client)
    }

    /// Logs the window in, and returns the connection on which that was done. What wants
    /// the password each time counts it once there.
    pub async fn log_in(&self, password: &Secret) -> Result<Client, ClientError> {
        let mut client = self.connect().await?;
        let ask = LoginAsk::In {
            password: password.clone(),
            once: false,
        };
        on(&mut client, &Request::Login(ask)).await?;
        if self.key.get().is_none() {
            let reply = on(&mut client, &Request::Login(LoginAsk::Key)).await?;
            if let Reply::Login(LoginReply::Key { key }) = reply {
                self.key.keep(key);
            }
        }
        Ok(client)
    }

    /// After somebody chose the first password here, or brought one along. That alone logs
    /// nobody in. True if the window was not logged in before, and is now.
    pub async fn chosen(&self, password: &Secret) -> bool {
        let shown = self.send(&Request::Login(LoginAsk::Show)).await;
        let Ok(Reply::Login(LoginReply::State(info))) = shown else {
            return false;
        };
        // In a room of somebody else, it can be that of the room. Then the window asks.
        info.has_password && !info.logged_in && self.log_in(password).await.is_ok()
    }

    /// A connection on which the PIN was given.
    pub async fn unlocked(&self, pin: &Secret) -> Result<Client, ClientError> {
        let mut client = self.connect().await?;
        on(&mut client, &Request::Unlock { pin: pin.clone() }).await?;
        Ok(client)
    }

    /// Sends one request on a connection of its own.
    pub async fn send(&self, request: &Request) -> Result<Reply, ClientError> {
        on(&mut self.connect().await?, request).await
    }

    /// Enters another room and returns the state of that one, where the
    /// daemon puts the connection.
    pub async fn enter(&self, request: &Request) -> Result<Reply, ClientError> {
        let mut client = self.connect().await?;
        on(&mut client, request).await?;
        on(&mut client, &Request::Status).await
    }

    /// Whether the room that was chosen is gone.
    pub fn is_gone(error: &ClientError) -> bool {
        matches!(error, ClientError::Refused(failure) if failure.code == UNKNOWN)
    }
}

pub async fn on(client: &mut Client, request: &Request) -> Result<Reply, ClientError> {
    let limit = match request {
        Request::Send { files, .. } if !files.is_empty() => FILE_ANSWER,
        Request::CopyFiles { .. } | Request::SaveFile { .. } | Request::Preview { .. } => {
            FILE_ANSWER
        }
        // Another machine does it, and the daemon gives up before this.
        Request::Share(ShareAsk::Guest { .. }) => GUEST_ANSWER,
        _ => ANSWER,
    };
    timeout(limit, client.request(request))
        .await
        .map_err(|_| silent(limit))?
}

fn silent(limit: Duration) -> ClientError {
    ClientError::Io(format!("it did not answer within {} s", limit.as_secs()))
}
