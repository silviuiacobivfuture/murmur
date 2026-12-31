//! Requests to the daemon, with a time limit on each.

use std::{path::Path, time::Duration};

use murmur_client::{Client, ClientError};
use murmur_core::{Label, Timestamp};
use murmur_proto::{
    ChangeAsk, ContextAsk, ControlReply, HELP_SECONDS, Item, Reply, Request, Sender, Status,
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
        let locked = match self.send(request).await {
            Err(CliError::Client(ClientError::Refused(failure)))
                if failure.code == "control.locked" =>
            {
                CliError::Client(ClientError::Refused(failure))
            }
            result => return result,
        };
        let Some(pin) = env.pin("PIN: ")? else {
            // An agent, or a script. It can still ask the Human for the change.
            let change = request.change().ok_or(locked)?;
            let ask = ChangeAsk::Ask {
                from: Sender::User,
                change,
                why: String::new(),
            };
            return self.send(&Request::Change(ask)).await;
        };
        // This unlocks only the current connection, so it ends with the command.
        self.send(&Request::Unlock { pin }).await?;
        self.is_unlocked = true;
        self.send(request).await
    }

    /// Shows that the Human is here, if the room has a PIN. What follows then counts
    /// as written by them.
    pub async fn unlock(&mut self, env: &mut Env, status: &Status) -> Result<(), CliError> {
        if status.pin_set && !self.is_unlocked {
            let pin = env.pin("PIN: ")?.ok_or(CliError::PinNeedsTerminal)?;
            self.send(&Request::Unlock { pin }).await?;
            self.is_unlocked = true;
        }
        Ok(())
    }

    async fn send(&mut self, request: &Request) -> Result<Reply, CliError> {
        let limit = match request {
            Request::Status | Request::History { .. } => QUICK,
            Request::Join { .. } | Request::AcceptInvitation { .. } => JOINING,
            Request::Context(ContextAsk::Help(_)) => HELP,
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
        keep: impl Fn(&Item) -> bool,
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
