//! Lets another Human join a room, or a further machine of one who was
//! invited. Neither gets the murmur password.

mod error;

use std::sync::Arc;

use murmur_core::{Label, MachineId, NameError, Named};
use murmur_engine::EngineError;
use murmur_net::{NetError, Peer};
use murmur_pair::Verifier;
use murmur_proto::{Invitation, InvitationInfo, Reply, Secret, decode, encode};
use serde::{Deserialize, Serialize};

pub use error::InvitationError;

use crate::{
    DaemonError,
    guard::{self, blocking, stored_pin},
    house::{House, Room},
    hub::{Active, Hub, lock, now},
    login::Compared,
    own,
    profile::random,
};

/// Open invitations of this machine. Not shared.
const INVITATIONS: &str = "invitations";
/// Those that let a machine in, until they would have ended. Not shared.
const USED: &str = "invitations_used";
const LIFETIME_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// Of one that a machine asks for and uses by itself.
const SHORT_MILLIS: u64 = 10 * 60 * 1000;
/// More than anybody needs at once.
const MAX_OPEN: usize = 32;

#[derive(Serialize, Deserialize)]
struct Open {
    id: [u8; 8],
    /// Who is invited, or `None` for a machine of the same Human.
    human: Option<Label>,
    verifier: Vec<u8>,
    expires: u64,
}

/// The answer can be lost on its way. The machine then tries again, and nobody
/// else can with the same invitation.
#[derive(Serialize, Deserialize)]
struct Used {
    id: [u8; 8],
    by: MachineId,
    verifier: Vec<u8>,
    expires: u64,
}

/// Not of a machine that was removed since.
fn load_used(active: &Active) -> Result<Vec<Used>, DaemonError> {
    let stored = active.engine.setting(USED)?;
    let used: Option<Vec<Used>> = stored.and_then(|bytes| decode(&bytes).ok());
    let mut used = used.unwrap_or_default();
    let now = now();
    used.retain(|one| one.expires > now && one.expires <= now + LIFETIME_MILLIS);
    used.retain(|one| active.engine.is_member(one.by));
    Ok(used)
}

fn load(active: &Active) -> Result<Vec<Open>, DaemonError> {
    let stored = active.engine.setting(INVITATIONS)?;
    let open: Option<Vec<Open>> = stored.and_then(|bytes| decode(&bytes).ok());
    let mut open = open.unwrap_or_default();
    // The clock may have been wrong when it was made.
    let now = now();
    open.retain(|one| one.expires > now && one.expires <= now + LIFETIME_MILLIS);
    Ok(open)
}

fn save(active: &Active, open: &Vec<Open>) -> Result<(), DaemonError> {
    let bytes = encode(open).map_err(|_| EngineError::Internal)?;
    Ok(active.engine.set_setting(INVITATIONS, &bytes)?)
}

pub(crate) fn list(active: &Active) -> Vec<InvitationInfo> {
    let info = |one: Open| InvitationInfo {
        human: one.human,
        expires: one.expires,
    };
    let open = load(active).unwrap_or_default();
    open.into_iter().map(info).collect()
}

/// Makes a code for `human`, or for another machine of this one. `owner` is what
/// the owner of the room is called from now on.
pub(crate) async fn create(
    house: &House,
    room: &Room,
    (human, owner): (Option<Label>, Option<Label>),
    password: Option<Secret>,
    compared: &Compared,
) -> Result<Reply, DaemonError> {
    let hub = &room.hub;
    let is_owners = hub.with(|active| Ok::<_, DaemonError>(active.engine.is_owners()))?;
    match (&human, is_owners) {
        (Some(human), true) => {
            // An agent can run commands too. It does not know the password.
            let password = password.ok_or(InvitationError::PasswordNeeded)?;
            compared.note(&guard::compare(hub, password).await?);
            hub.update(|engine| {
                engine.check_human_name(human)?;
                if owner.as_ref() == Some(human) {
                    return Err(NameError::taken(Named::Human, human, None, &[]).into());
                }
                match owner {
                    Some(owner) => engine.name_human(None, owner, now()),
                    None => Ok(()),
                }
            })?;
            if hub.with(|active| Ok::<_, DaemonError>(active.engine.human_name(None).is_none()))? {
                return Err(InvitationError::NameNeeded.into());
            }
        }
        (Some(_), false) => return Err(EngineError::OwnerOnly.into()),
        (None, true) => return Err(InvitationError::OwnMachine.into()),
        // `login::check` and `guard::check` have made sure of both, if there are any.
        (None, false) => {
            if let Some(password) = password {
                compared.note(&own::password::typed(house, password).await?);
            } else if house.own.group().is_none()
                && hub.with(|active| stored_pin(&active.engine))?.1.is_none()
            {
                return Err(InvitationError::PinNeeded.into());
            }
        }
    }
    issue(room, human, false).await
}

/// For whoever checked that the Human wants it. `by_itself`: for one of their machines, which
/// asks for it and uses it at once. Several can do that at the same moment.
pub(crate) async fn issue(
    room: &Room,
    human: Option<Label>,
    by_itself: bool,
) -> Result<Reply, DaemonError> {
    let hub = &room.hub;
    let outdated = lock(&hub.links).iter().find_map(|(id, link)| {
        let is_old = link
            .protocol
            .is_some_and(|protocol| protocol < murmur_proto::GUESTS_PROTOCOL);
        is_old.then_some(*id)
    });
    if let Some(machine) = outdated {
        let name = hub.machine_name(machine);
        return Err(DaemonError::from(NetError::Outdated { here: false }).about(name));
    }
    let bound = room.net.port().local_address()?;
    let invitation = Invitation {
        through: hub.network.own_address(bound).await?,
        room: hub.room_id().ok_or(DaemonError::NoRoom)?,
        id: random()?,
        secret: random()?,
        is_own: human.is_none(),
    };
    let secret = invitation.password();
    let verifier = blocking(move || Verifier::create(&secret.0)).await?;
    let expires = match by_itself {
        true => now() + SHORT_MILLIS,
        false => now() + LIFETIME_MILLIS,
    };
    hub.with(|active| {
        let mut open = load(active)?;
        // Else a new one for the same Human replaces the old one.
        open.retain(|one| by_itself || one.human != human);
        if by_itself && open.len() >= MAX_OPEN {
            open.remove(0);
        }
        if open.len() >= MAX_OPEN {
            return Err(InvitationError::TooMany.into());
        }
        open.push(Open {
            id: invitation.id,
            human,
            verifier: verifier.to_bytes().to_vec(),
            expires,
        });
        save(active, &open)
    })?;
    hub.changed();
    let code = invitation.code();
    Ok(Reply::Invited { code, expires })
}

/// Makes open invitations useless, for one Human or for this one's machines.
pub(crate) fn cancel(hub: &Hub, human: &Option<Label>) -> Result<(), DaemonError> {
    let is_known = hub.with(|active| {
        let mut open = load(active)?;
        let before = open.len();
        open.retain(|one| one.human != *human);
        save(active, &open)?;
        Ok::<_, DaemonError>(open.len() < before)
    })?;
    hub.changed();
    is_known.then_some(()).ok_or(InvitationError::Gone.into())
}

/// What checks the secret of an invitation that is open, or that let this very
/// machine in.
pub(crate) fn verifier(
    hub: &Hub,
    id: &[u8; 8],
    joiner: MachineId,
) -> Result<Option<Vec<u8>>, DaemonError> {
    hub.with(|active| {
        let open = load(active)?.into_iter();
        let mut found = open.filter(|one| one.id == *id);
        if let Some(one) = found.next() {
            return Ok(Some(one.verifier));
        }
        let mut used = load_used(active)?.into_iter();
        let used = used.find(|one| one.id == *id && one.by == joiner);
        Ok::<_, DaemonError>(used.map(|one| one.verifier))
    })
}

/// Admits a machine that has proved the secret. Works for one machine.
pub(crate) fn redeem(
    hub: &Arc<Hub>,
    peer: &Peer,
    id: &[u8; 8],
    name: Label,
) -> Result<bool, DaemonError> {
    let used = hub.with(|active| {
        let mut before = load_used(active)?;
        if before.iter().any(|one| one.id == *id && one.by == peer.id) {
            return Ok(Some(None));
        }
        let mut open = load(active)?;
        let Some(place) = open.iter().position(|one| one.id == *id) else {
            return Ok(None);
        };
        // Before it is admitted, so that a crash cannot leave it valid.
        let used = open.remove(place);
        save(active, &open)?;
        before.push(Used {
            id: *id,
            by: peer.id,
            verifier: used.verifier.clone(),
            expires: used.expires,
        });
        let bytes = encode(&before).map_err(|_| EngineError::Internal)?;
        active.engine.set_setting(USED, &bytes)?;
        Ok::<_, DaemonError>(Some(Some(used)))
    })?;
    let used = match used {
        Some(Some(used)) => used,
        // It is in already, and only did not hear so.
        Some(None) => return Ok(true),
        None => return Ok(false),
    };
    hub.update(|engine| match used.human {
        Some(human) => engine.admit_human(human, peer.id, name, now()),
        None => engine.admit(peer.id, name, now()),
    })?;
    Ok(true)
}
