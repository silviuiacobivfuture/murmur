//! Creating, joining, leaving and securing rooms from the page. Like everything
//! that `Rule::manages` marks, it needs the PIN of the page. Without one it is
//! possible only on the machine that serves the page: whoever finds a phone
//! must not be able to move the Human's machines.

use std::{net::SocketAddr, time::Duration};

use murmur_core::Label;
use murmur_proto::{FirstPin, Reply, Request, Secret, Status};
use serde::{Deserialize, Serialize};

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    owner::Owners,
    phones::Paired,
    respond::{Response, done, json},
    unlocked::{ask, connect},
};

/// Joining takes as long as in the window.
const JOINING: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    name: Label,
    /// What to call this machine there.
    machine: Label,
    /// `None` takes the default one of this machine.
    password: Option<Secret>,
    #[serde(default)]
    pin: FirstPin,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Join {
    /// As found by `find`.
    through: SocketAddr,
    room: Option<[u8; 16]>,
    machine: Label,
    password: Secret,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Leave {
    /// The name of the room, typed by the Human. Needed if nobody else is in the
    /// room, because it is gone afterwards.
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Password {
    new: Secret,
    current: Option<Secret>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

/// Where the page goes on.
#[derive(Serialize)]
struct Entered {
    #[serde(rename = "session")]
    room: String,
    name: Label,
}

impl Owners {
    /// Refuses what manages rooms, unless the Human showed the PIN of the page or
    /// sits at this machine.
    pub(crate) async fn check_managing(
        &self,
        daemon: &Daemon,
        status: &Status,
        paired: &Paired,
        is_here: bool,
    ) -> Result<(), WebError> {
        // With a PIN this passes only if it was given.
        self.check_page(daemon, status, paired).await?;
        if is_here {
            return Ok(());
        }
        let home = status.rooms.iter().find(|one| one.has_page);
        let is_set = match home.filter(|one| !one.is_shown) {
            None => status.pin_set,
            Some(home) => {
                let there = Daemon {
                    room: Some(home.id.clone()),
                    open: None,
                    ..daemon.clone()
                };
                there.status().await?.pin_set
            }
        };
        if is_set {
            return Ok(());
        }
        let this = status.machines.iter().find(|machine| machine.is_this);
        let name = this.map_or_else(|| "this machine".into(), |this| this.name.to_string());
        Err(WebError::OnlyHere(name))
    }
}

/// Moves a connection into another room, and says which one it is.
pub(crate) async fn enter(daemon: &Daemon, request: &Request) -> Result<Response, WebError> {
    let mut client = connect(daemon).await?;
    ask(&mut client, request, JOINING).await?;
    // The daemon has put this connection into the new room.
    match ask(&mut client, &Request::Status, PATIENCE).await? {
        Reply::Status(status) => {
            let shown = status.rooms.into_iter().find(|one| one.is_shown);
            let shown = shown.ok_or_else(unexpected)?;
            json(&Entered {
                room: shown.id,
                name: shown.name,
            })
        }
        _ => Err(unexpected()),
    }
}

pub(crate) async fn create(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError> {
    let Create {
        name,
        machine,
        password,
        pin,
    } = parse(body)?;
    let request = Request::CreateRoom {
        room: name,
        machine,
        password,
        another: true,
        pin,
    };
    enter(daemon, &request).await
}

pub(crate) async fn join(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError> {
    let Join {
        through,
        room,
        machine,
        password,
    } = parse(body)?;
    let request = Request::Join {
        through,
        machine,
        password,
        room,
        another: true,
    };
    enter(daemon, &request).await
}

/// The rooms of the Human's other machines.
pub(crate) async fn find(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError> {
    let Nothing {} = parse(body)?;
    match daemon.ask_within(&Request::FindRooms, JOINING).await? {
        found @ Reply::Rooms { .. } => json(&found),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn leave(
    owners: &Owners,
    daemon: &Daemon,
    status: &Status,
    body: &[u8],
) -> Result<Response, WebError> {
    let Leave { name } = parse(body)?;
    let is_last = status.machines.iter().all(|machine| machine.is_this);
    let is_named = status.room.as_ref().map(Label::as_str) == name.as_deref().map(str::trim);
    if is_last && !is_named {
        return Err(WebError::Invalid(
            "nobody else is in this room, so its name has to be typed to leave it".into(),
        ));
    }
    match owners.ask(daemon, &Request::Leave).await? {
        Reply::Done => Ok(done()),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn change_password(
    owners: &Owners,
    daemon: &Daemon,
    body: &[u8],
) -> Result<Response, WebError> {
    let Password { new, current } = parse(body)?;
    let request = Request::ChangePassword {
        password: new,
        current,
    };
    match owners.ask(daemon, &request).await? {
        Reply::Done => Ok(done()),
        _ => Err(unexpected()),
    }
}
