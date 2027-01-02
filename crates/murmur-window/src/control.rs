//! Sends requests to the daemon. With a PIN set, the Human's own actions
//! work only on a connection that was unlocked, so one is kept for them. The
//! PIN itself is never kept: locking means closing that connection.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex as Shared, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_proto::{
    ContextAsk, GuestAsk, LogAsk, LoginAsk, Reply, Request, RouteAsk, Secret, ShareAsk, SshAsk,
};
use tokio::{sync::Mutex, time::sleep};

use crate::{
    own,
    target::{Target, on},
    text,
    work_link::WorkLink,
};

/// The code of the answer to an action that needs the PIN first.
pub const LOCKED: &str = "control.locked";
/// It would let more pass without the Human, and the room has no PIN yet.
pub const NEEDS_PIN: &str = "change.needs_pin";
/// The Human is not logged in here, or this wants the password each time.
pub const NEEDS_LOGIN: [&str; 2] = ["login.needed", "login.password"];
/// Without input for this long, the window locks itself.
pub const IDLE_MILLIS: u64 = 10 * 60 * 1000;

const CHECK: Duration = Duration::from_secs(15);

pub struct Control {
    target: Arc<Target>,
    /// Set while unlocked. Requests on it are answered one after the other.
    client: Mutex<Option<Client>>,
    /// Another one, on which Claude writes texts for minutes. Away while it does.
    writer: Mutex<Option<Client>>,
    /// The one on which the password opened the log. Other machines may answer slowly.
    log: Mutex<Option<Client>>,
    pub work: WorkLink,
    /// For what machines say about themselves and are asked to set, which can
    /// take a while.
    machines: WorkLink,
    /// The last input, in Unix milliseconds, so that sleep counts as well.
    touched: Arc<AtomicU64>,
}

impl Control {
    pub fn new(target: Arc<Target>, touched: Arc<AtomicU64>) -> Self {
        let machines = WorkLink::new(target.clone());
        machines.show(true);
        Self {
            work: WorkLink::new(target.clone()),
            machines,
            target,
            client: Mutex::new(None),
            writer: Mutex::new(None),
            log: Mutex::new(None),
            touched,
        }
    }

    /// Carries out a request. The second value tells whether the window is
    /// unlocked now, if that changed.
    pub async fn ask(&self, request: &Request) -> (Result<Reply, ClientError>, Option<bool>) {
        let (result, unlocked) = self.carry_out(request).await;
        if result.is_ok()
            && let Some(password) = brought(request)
            && self.target.chosen(password).await
        {
            // Connections from before do not have the login.
            self.lock().await;
            return (result, Some(false));
        }
        (result, unlocked)
    }

    async fn carry_out(&self, request: &Request) -> (Result<Reply, ClientError>, Option<bool>) {
        match request {
            Request::Unlock { pin } => match self.unlock(pin).await {
                Ok(()) => (Ok(Reply::Done), Some(true)),
                Err(error) => (Err(error), None),
            },
            Request::Login(LoginAsk::In { password, .. }) => {
                match self.target.log_in(password).await {
                    Ok(client) => {
                        self.touched.store(text::now(), Ordering::Relaxed);
                        *self.client.lock().await = Some(client);
                        // A PIN that was given before is gone with its connection.
                        (Ok(Reply::Done), Some(false))
                    }
                    Err(error) => (Err(error), None),
                }
            }
            Request::SetPin { current, new, .. } => {
                self.set_pin(request, current.as_ref(), new.as_ref()).await
            }
            Request::ResetPin { new, .. } => self.set_pin(request, None, new.as_ref()).await,
            Request::AcceptInvitation { .. }
            | Request::CreateRoom { .. }
            | Request::Join { .. } => (self.target.enter(request).await, None),
            Request::Log(LogAsk::Open { .. } | LogAsk::Close | LogAsk::Read { .. }) => {
                (self.log(request).await, None)
            }
            Request::Context(ContextAsk::Help(_)) => (self.write(request).await, None),
            Request::Work(_) | Request::Block(_) => (self.work.ask(request).await, None),
            Request::Machine(_)
            | Request::Control(_)
            | Request::Drive(_)
            | Request::Ssh(SshAsk::Look { .. }) => (self.machines.ask(request).await, None),
            Request::Login(LoginAsk::Out { .. }) => {
                let result = self.target.send(request).await;
                let has_ended = own::ends_login(request, &result);
                if has_ended {
                    *self.client.lock().await = None;
                }
                (result, has_ended.then_some(false))
            }
            _ if !is_controlled(request) => (self.target.send(request).await, None),
            _ => {
                let mut kept = self.client.lock().await;
                let Some(client) = kept.as_mut() else {
                    drop(kept);
                    return (self.target.send(request).await, None);
                };
                let result = on(client, request).await;
                if matches!(result, Ok(_) | Err(ClientError::Refused(_))) {
                    return (result, None);
                }
                // The connection is lost or out of step, and its unlocking with it.
                *kept = None;
                (result, Some(false))
            }
        }
    }

    /// The log is open on one connection and ends with it.
    async fn log(&self, request: &Request) -> Result<Reply, ClientError> {
        let mut kept = self.log.lock().await;
        if matches!(request, Request::Log(LogAsk::Close)) {
            *kept = None;
            return Ok(Reply::Done);
        }
        let mut client = match kept.take() {
            Some(client) => client,
            None => self.target.connect().await?,
        };
        let result = on(&mut client, request).await;
        if matches!(result, Ok(_) | Err(ClientError::Refused(_))) {
            *kept = Some(client);
        }
        result
    }

    async fn write(&self, request: &Request) -> Result<Reply, ClientError> {
        let Some(mut client) = self.writer.lock().await.take() else {
            return self.target.send(request).await;
        };
        let result = on(&mut client, request).await;
        let is_usable = matches!(result, Ok(_) | Err(ClientError::Refused(_)));
        // The window may have locked itself meanwhile.
        if is_usable && self.client.lock().await.is_some() {
            *self.writer.lock().await = Some(client);
        }
        result
    }

    async fn unlock(&self, pin: &Secret) -> Result<(), ClientError> {
        let client = self.target.unlocked(pin).await?;
        self.touched.store(text::now(), Ordering::Relaxed);
        *self.client.lock().await = Some(client);
        *self.writer.lock().await = self.target.unlocked(pin).await.ok();
        self.work.unlock(pin).await;
        self.machines.unlock(pin).await;
        Ok(())
    }

    async fn set_pin(
        &self,
        request: &Request,
        current: Option<&Secret>,
        new: Option<&Secret>,
    ) -> (Result<Reply, ClientError>, Option<bool>) {
        if let Some(current) = current
            && let Err(error) = self.unlock(current).await
        {
            return (Err(error), None);
        }
        let result = match self.client.lock().await.as_mut() {
            Some(client) => on(client, request).await,
            None => self.target.send(request).await,
        };
        if result.is_err() {
            let unlocked = self.client.lock().await.is_some();
            return (result, Some(unlocked));
        }
        // Whoever just chose the PIN does not have to type it again.
        let unlocked = match new {
            Some(new) => self.unlock(new).await.is_ok(),
            None => false,
        };
        if !unlocked {
            self.lock().await;
        }
        (result, Some(unlocked))
    }

    pub async fn lock(&self) {
        self.work.lock();
        self.machines.lock();
        *self.client.lock().await = None;
        *self.writer.lock().await = None;
        *self.log.lock().await = None;
    }

    /// Forgets the connection after the daemon has gone. True if there was one.
    pub fn lost(&self) -> bool {
        self.work.lock();
        self.machines.lock();
        if let Ok(mut writer) = self.writer.try_lock() {
            *writer = None;
        }
        if let Ok(mut log) = self.log.try_lock() {
            *log = None;
        }
        // A request in progress holds the lock and finds out by itself.
        self.client
            .try_lock()
            .is_ok_and(|mut client| client.take().is_some())
    }
}

/// The password that this machine has from now on, if it had none.
fn brought(request: &Request) -> Option<&Secret> {
    match request {
        Request::CreateRoom { password, .. } => password.as_ref(),
        Request::Join { password, .. }
        | Request::ChangePassword {
            password,
            current: None,
        } => Some(password),
        _ => None,
    }
}

/// One for each room in which the Human answered something, since each has a
/// PIN of its own.
pub struct Controls {
    target: Arc<Target>,
    shown: Arc<Control>,
    /// Of the rooms that are not shown, by ID.
    others: Shared<HashMap<String, Arc<Control>>>,
    touched: Arc<AtomicU64>,
}

impl Controls {
    pub fn new(shown: Arc<Target>, touched: Arc<AtomicU64>) -> Self {
        Self {
            target: shown.clone(),
            shown: Arc::new(Control::new(shown, touched.clone())),
            others: Shared::default(),
            touched,
        }
    }

    /// Without a room it is the one that is shown.
    pub fn of(&self, room: Option<String>) -> Arc<Control> {
        let Some(room) = room else {
            return self.shown.clone();
        };
        let mut others = self.others.lock().unwrap_or_else(PoisonError::into_inner);
        let new = || {
            let target = self.target.beside(room.clone());
            Arc::new(Control::new(Arc::new(target), self.touched.clone()))
        };
        others.entry(room.clone()).or_insert_with(new).clone()
    }

    /// Those that are not shown, which are forgotten here.
    fn take_others(&self) -> HashMap<String, Arc<Control>> {
        let mut others = self.others.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *others)
    }

    pub async fn lock(&self) {
        self.take_others();
        self.shown.lock().await;
    }

    /// Forgets every connection after the daemon has gone. True if the shown
    /// room was unlocked.
    pub fn lost(&self) -> bool {
        self.take_others();
        self.shown.lost()
    }

    /// Returns once the window was unlocked and left alone for too long.
    pub async fn idle(&self) {
        loop {
            sleep(CHECK).await;
            if self.is_idle() && self.lost() {
                return;
            }
        }
    }

    fn is_idle(&self) -> bool {
        let touched = self.touched.load(Ordering::Relaxed);
        text::now().saturating_sub(touched) >= IDLE_MILLIS
    }
}

/// Requests that never need the PIN run side by side on their own connections,
/// so that a large file does not hold up anything else.
fn is_controlled(request: &Request) -> bool {
    !matches!(
        request,
        Request::Status
            | Request::History { .. }
            | Request::Find(_)
            | Request::SaveFile { .. }
            | Request::Preview { .. }
            | Request::Storage
            | Request::Nets
            // Needs the murmur password instead, and can take a while.
            | Request::ChangeNets { .. }
            | Request::CopyFiles { .. }
            | Request::Inbox
            // Other machines answer, which can take long.
            | Request::Share(
                ShareAsk::Show
                    | ShareAsk::Done { .. }
                    | ShareAsk::Guest {
                        guest: GuestAsk::Look { .. } | GuestAsk::Drive { .. },
                        ..
                    }
            )
            | Request::MarkRead { .. }
            // Takes seconds, and sends nothing.
            | Request::Route(RouteAsk::Find { .. } | RouteAsk::Show)
            // Claude takes long to write, and can be stopped meanwhile.
            | Request::Context(
                ContextAsk::Show { .. }
                    | ContextAsk::AsRead { .. }
                    | ContextAsk::Proposals
                    | ContextAsk::StopHelp { .. }
            )
    )
}
