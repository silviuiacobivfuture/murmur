//! The other Humans: inviting them, removing them, and entering the room of
//! somebody else. This decides who has access, so it needs the PIN.

use std::time::Duration;

use murmur_core::Label;
use murmur_proto::{Reply, Request, Secret};
use serde::{Deserialize, Serialize};

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    owner::Owners,
    phones::Paired,
    respond::{Response, json},
    unlocked::{ask, connect},
};

/// Joining takes as long as in the window.
const JOINING: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Invite {
    /// `None` is for another machine of an invited Human.
    human: Option<Label>,
    owner: Option<Label>,
    password: Option<Secret>,
}

/// Holds a secret, which only the page that asked gets.
#[derive(Serialize)]
struct Invited {
    code: Secret,
    expires: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CancelInvitation {
    human: Option<Label>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NameHuman {
    name: Label,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RemoveHuman {
    human: Label,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Accept {
    code: Secret,
    machine: Label,
    /// As in the request.
    #[serde(default)]
    own: bool,
}

#[derive(Serialize)]
struct Entered {
    #[serde(rename = "session")]
    room: String,
    name: Label,
}

impl From<CancelInvitation> for Request {
    fn from(CancelInvitation { human }: CancelInvitation) -> Self {
        Self::CancelInvitation { human }
    }
}

impl From<NameHuman> for Request {
    fn from(NameHuman { name }: NameHuman) -> Self {
        Self::NameHuman { name }
    }
}

impl From<RemoveHuman> for Request {
    fn from(RemoveHuman { human }: RemoveHuman) -> Self {
        Self::RemoveHuman { human }
    }
}

pub(crate) async fn invite(
    owners: &Owners,
    daemon: &Daemon,
    body: &[u8],
) -> Result<Response, WebError> {
    let Invite {
        human,
        owner,
        password,
    } = parse(body)?;
    let request = Request::Invite {
        human,
        owner,
        password,
    };
    match owners.ask(daemon, &request).await? {
        Reply::Invited { code, expires } => json(&Invited { code, expires }),
        _ => Err(unexpected()),
    }
}

/// Enters another room and says which one it is.
/// The daemon lets anybody at the computer do that, but a lost phone must not be
/// able to.
pub(crate) async fn accept(
    owners: &Owners,
    daemon: &Daemon,
    body: &[u8],
    paired: &Paired,
) -> Result<Response, WebError> {
    let Accept { code, machine, own } = parse(body)?;
    owners
        .check_page(daemon, &daemon.status().await?, paired)
        .await?;
    let request = Request::AcceptInvitation {
        code,
        machine,
        another: true,
        own,
    };
    let mut client = connect(daemon).await?;
    ask(&mut client, &request, JOINING).await?;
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
