//! Requests to the daemon, with a time limit on each.

use std::{path::Path, time::Duration};

use murmur_client::{Client, ClientError};
use murmur_core::{Label, Timestamp};
use murmur_proto::{
    AroundAsk, ChangeAsk, ContextAsk, ControlReply, Failure, HELP_SECONDS, Item, LoginAsk,
    LoginInfo, LoginReply, NamedChange, PeopleAsk, Reply, Request, Secret, Sender, Status,
};
use tokio::time::timeout;

use crate::{CliError, Env, commands::there};

const QUICK: Duration = Duration::from_secs(15);
/// May derive keys or wait for a slow connection.
const SLOW: Duration = Duration::from_secs(120);
/// Claude writes a text, perhaps on another machine, which gives up first.
const HELP: Duration = Duration::from_secs(HELP_SECONDS + 60);
/// Joining a room with a long history takes as long as it needs. The daemon
/// gives up when nothing more arrives.
const JOINING: Duration = Duration::from_secs(60 * 60);
const PAGE: u16 = 200;
/// Bounds how far back a filtered view searches.
const MAX_PAGES: usize = 25;

/// How every command asks for it.
pub const PASSWORD: &str = "Murmur password: ";

/// `once`: only for this command, since a script has no terminal of its own.
pub fn log_in(password: Secret, once: bool) -> Request {
    Request::Login(LoginAsk::In { password, once })
}

pub struct Daemon {
    client: Client,
    /// The PIN was given over this connection.
    is_unlocked: bool,
}

pub struct Found {
    pub items: Vec<Item>,
    /// True if the search stopped before the oldest entry.
    pub gave_up: bool,
}

impl Daemon {
    pub async fn connect(env: &Env) -> Result<Self, CliError> {
        let mut daemon = Self::open(&env.socket).await?;
        if let Some(room) = &env.room {
            let room = room.clone();
            match daemon.send(&Request::Select { room }).await {
                // Then it is a room that only the other machine is in.
                Err(error) if env.on.is_some() && error.failure().code == "room.unknown" => {}
                selected => selected.map(|_| ())?,
            }
        }
        Ok(daemon)
    }

    pub async fn open(socket: &Path) -> Result<Self, CliError> {
        let client = timeout(QUICK, Client::connect(socket))
            .await
            .map_err(|_| CliError::DaemonTimeout)??;
        Ok(Self {
            client,
            is_unlocked: false,
        })
    }

    /// Sends a request, or has the machine of `env.on` carry it out. If only the Human
    /// may do this, asks for the PIN once.
    pub async fn request(&mut self, env: &mut Env, request: &Request) -> Result<Reply, CliError> {
        match env.on.clone() {
            Some(machine) => there::carry_out(self, env, machine, request).await,
            None => self.here(env, request).await,
        }
    }

    pub(crate) async fn here(
        &mut self,
        env: &mut Env,
        request: &Request,
    ) -> Result<Reply, CliError> {
        match self.send(request).await {
            // Each command holds what is awaited here, so the rare and large part is on the
            // heap. The stack is small on Windows.
            Err(CliError::Client(ClientError::Refused(refused))) => {
                Box::pin(self.proven(env, request, refused)).await
            }
            result => result,
        }
    }

    /// Asks for what was missing, and sends the request again.
    async fn proven(
        &mut self,
        env: &mut Env,
        request: &Request,
        mut refused: Failure,
    ) -> Result<Reply, CliError> {
        let mut shown: Vec<String> = Vec::new();
        loop {
            let proof = match refused.code.as_str() {
                // Once each, so that a wrong answer of the daemon asks nobody for ever.
                code if shown.iter().any(|one| one == code) => {
                    return Err(CliError::Client(ClientError::Refused(refused)));
                }
                "control.locked" => env.human_pin()?.map(|pin| Request::Unlock { pin }),
                "login.needed" => self.login(env).await?,
                "login.password" => {
                    let typed = env.human_password(PASSWORD)?;
                    typed.map(|password| log_in(password, env.is_piped))
                }
                "login.agent" => None,
                _ => return Err(CliError::Client(ClientError::Refused(refused))),
            };
            let Some(proof) = proof else {
                if let Some(session) = env.typed_in.clone()
                    && let Some(waits) = self.ask_typed(env, &session, request).await?
                {
                    return Ok(waits);
                }
                // An agent, or a script. It can still ask the Human for the change.
                let change = request.change();
                let change = change.ok_or(CliError::Client(ClientError::Refused(refused)))?;
                let ask = ChangeAsk::Ask {
                    from: Sender::User,
                    change,
                    why: String::new(),
                };
                return self.send(&Request::Change(ask)).await;
            };
            self.send(&proof).await?;
            self.is_unlocked |= refused.code == "control.locked";
            shown.push(refused.code);
            refused = match self.send(request).await {
                Err(CliError::Client(ClientError::Refused(failure))) => failure,
                result => return result,
            };
        }
    }

    /// Leaves what was typed in a Claude to the Human, since an agent could type it too.
    /// `None` if it needs more than a login, or cannot wait.
    async fn ask_typed(
        &mut self,
        env: &Env,
        session: &str,
        request: &Request,
    ) -> Result<Option<Reply>, CliError> {
        let status = self.status().await?;
        let Some(machine) = this_machine(&status) else {
            return Ok(None);
        };
        let Some(change) = NamedChange::typed(machine.clone(), request) else {
            return Ok(None);
        };
        // On its own, since a request about a Claude goes to the room of that Claude.
        let find = Request::FindAgent {
            claude_session: session.into(),
        };
        let found = match Self::open(&env.socket).await {
            Ok(mut other) => other.send(&find).await,
            Err(error) => Err(error),
        };
        let agent = match found {
            Ok(Reply::Enabled { address, .. }) => address.agent,
            _ => return self.ask_from(Sender::User, change).await.map(Some),
        };
        match self.ask_from(Sender::Agent(agent), change.clone()).await {
            // It is in another room.
            Err(error) if error.failure().code == "agent.not_enabled" => {
                self.ask_from(Sender::User, change).await.map(Some)
            }
            result => result.map(Some),
        }
    }

    async fn ask_from(&mut self, from: Sender, change: NamedChange) -> Result<Reply, CliError> {
        let why = String::new();
        self.send(&Request::Change(ChangeAsk::Ask { from, change, why }))
            .await
    }

    /// What logs in here, once somebody typed it.
    async fn login(&mut self, env: &mut Env) -> Result<Option<Request>, CliError> {
        if env.is_piped {
            let password = env.human_password(PASSWORD)?;
            return Ok(password.map(|password| log_in(password, true)));
        }
        if !env.can_type() {
            return Ok(None);
        }
        env.note("You are not logged in here. murmur asks once in each terminal.");
        if let Some(room) = self.login_info().await?.from_room {
            env.note(&format!(
                "Your murmur password is the one that the room {room} had. It counts for all of \
                 murmur now."
            ));
        }
        let typed = env.human_password(PASSWORD)?;
        Ok(typed.map(|password| log_in(password, false)))
    }

    /// After somebody chose the first password here, or brought one along. Choosing it logs
    /// nobody in. If this fails, the next command asks.
    pub async fn chosen(&mut self, env: &Env, password: &Secret) -> Result<(), CliError> {
        if !self.login_info().await?.logged_in {
            let _ = self.send(&log_in(password.clone(), env.is_piped)).await;
        }
        Ok(())
    }

    /// Shows that the Human is here: logged in, and with the PIN if the room has one.
    /// What follows then counts as written by them.
    pub async fn unlock(&mut self, env: &mut Env, status: &Status) -> Result<(), CliError> {
        let has_password = status.login.as_ref().is_some_and(|it| it.has_password);
        if has_password && !self.login_info().await?.logged_in {
            let proof = Box::pin(self.login(env)).await?;
            let proof = proof.ok_or(CliError::PasswordNeedsTerminal)?;
            self.send(&proof).await?;
        }
        if status.pin_set && !self.is_unlocked {
            let pin = env.human_pin()?.ok_or(CliError::PinNeedsTerminal)?;
            self.send(&Request::Unlock { pin }).await?;
            self.is_unlocked = true;
        }
        Ok(())
    }

    /// Whether there is a password, and whether the Human is logged in here.
    pub async fn login_info(&mut self) -> Result<LoginInfo, CliError> {
        match self.ask_login(LoginAsk::Show).await? {
            LoginReply::State(info) => Ok(info),
            _ => Err(CliError::UnexpectedReply),
        }
    }

    /// For what needs nothing first.
    pub async fn ask_login(&mut self, ask: LoginAsk) -> Result<LoginReply, CliError> {
        match self.send(&Request::Login(ask)).await? {
            Reply::Login(reply) => Ok(reply),
            _ => Err(CliError::UnexpectedReply),
        }
    }

    async fn send(&mut self, request: &Request) -> Result<Reply, CliError> {
        let limit = match request {
            Request::Status | Request::History { .. } => QUICK,
            Request::Join { .. }
            | Request::AcceptInvitation { .. }
            | Request::People(PeopleAsk::Around(AroundAsk::Yes { .. } | AroundAsk::Enter { .. }))
            | Request::Login(LoginAsk::Join { .. } | LoginAsk::Enter { .. }) => JOINING,
            Request::Context(ContextAsk::Help(_)) => HELP,
            // All history and files can be in it.
            Request::Backup(_) => JOINING,
            _ => SLOW,
        };
        timeout(limit, self.client.request(request))
            .await
            .map_err(|_| CliError::DaemonTimeout)?
            .map_err(CliError::from)
    }

    /// For requests that have nothing to report but success, also of an answer that was
    /// sent, or that the Human still has to allow. `commands::finish` tells the two apart.
    pub async fn perform(&mut self, env: &mut Env, request: &Request) -> Result<Reply, CliError> {
        match self.request(env, request).await? {
            reply @ (Reply::Done | Reply::ChangeWaits { .. } | Reply::Sent { .. }) => Ok(reply),
            // Of another machine: it is away, or tries it at first.
            reply @ Reply::Control(ControlReply::Waits { .. } | ControlReply::Trying { .. }) => {
                Ok(reply)
            }
            _ => Err(CliError::UnexpectedReply),
        }
    }

    pub async fn status(&mut self) -> Result<Status, CliError> {
        match self.send(&Request::Status).await? {
            Reply::Status(status) => Ok(status),
            _ => Err(CliError::UnexpectedReply),
        }
    }

    /// Newest first.
    pub async fn history(
        &mut self,
        before: Option<Timestamp>,
        limit: u16,
    ) -> Result<Vec<Item>, CliError> {
        match self
            .send(&Request::History {
                before,
                limit,
                with: None,
            })
            .await?
        {
            Reply::Items { items } => Ok(items),
            _ => Err(CliError::UnexpectedReply),
        }
    }

    /// Finds up to `limit` matching entries, newest first.
    pub async fn search(
        &mut self,
        limit: usize,
        mut keep: impl FnMut(&Item) -> bool,
    ) -> Result<Found, CliError> {
        let mut items = Vec::new();
        let mut before = None;
        for _ in 0..MAX_PAGES {
            let page = self.history(before, PAGE).await?;
            let last = page.last().map(|item| item.timestamp);
            let full = page.len() >= usize::from(PAGE);
            items.extend(page.into_iter().filter(|item| keep(item)));
            if items.len() >= limit {
                items.truncate(limit);
                return Ok(Found {
                    items,
                    gave_up: false,
                });
            }
            if !full || last == before {
                return Ok(Found {
                    items,
                    gave_up: false,
                });
            }
            before = last;
        }
        Ok(Found {
            items,
            gave_up: true,
        })
    }
}

/// This machine's name in the room.
pub fn this_machine(status: &Status) -> Option<&Label> {
    status
        .machines
        .iter()
        .find(|machine| machine.is_this)
        .map(|machine| &machine.name)
}
