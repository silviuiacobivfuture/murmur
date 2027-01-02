//! Logging in on a new machine: with the password it becomes one of the Human's.

use std::{collections::BTreeMap, net::SocketAddr, sync::Arc};

use murmur_core::Label;
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_pair::PairError;
use murmur_proto::{
    FoundHuman, HostMessage, JoinerMessage, LoginReply, PeerOwnAnswer, Reply, Secret,
};
use tokio::{task::JoinSet, time::timeout};

use super::{adopt, in_rooms, password, told};
use crate::{
    DaemonError, InvitationError, OwnError,
    find::{self, SEARCH_TIMEOUT},
    house::{House, Room},
    invite, join,
    login::Compared,
};

/// Whose machine this is, for one that wants to log in.
pub(crate) fn found_here(house: &House, is_own: bool) -> Option<HostMessage> {
    let group = house.own.group().filter(|group| !group.is_removed())?;
    let (id, _) = group.room()?;
    if !is_own {
        return Some(HostMessage::Own {
            group: id,
            name: None,
            machines: Vec::new(),
        });
    }
    let name = in_rooms(house).into_iter().find_map(|room| {
        let name = room.hub.with(|active| {
            let engine = &active.engine;
            Ok::<_, DaemonError>(engine.human_name(engine.human_of(engine.id())))
        });
        name.ok()?
    });
    let machines = told::info(house).machines;
    Some(HostMessage::Own {
        group: id,
        name,
        machines: machines.into_iter().map(|machine| machine.name).collect(),
    })
}

/// Asks the other computers of this user.
pub(crate) async fn find(house: &House) -> Result<LoginReply, DaemonError> {
    let net = &house.first().net;
    let own = net.port().local_address()?;
    let mut probes = JoinSet::new();
    for address in house.network.candidates().await? {
        if address != own {
            let net = net.clone();
            probes.spawn(async move {
                match timeout(SEARCH_TIMEOUT, describe(&net, address)).await {
                    Ok(Ok(found)) => Ok(found),
                    _ => Err(address),
                }
            });
        }
    }
    let here = house.own.group().and_then(|group| group.room_id());
    let (mut humans, mut silent) = (BTreeMap::new(), Vec::new());
    for answer in probes.join_all().await {
        match answer {
            Ok(Some(found)) if Some(found.group) != here => {
                // Each machine of the group says the same.
                humans.entry(found.group).or_insert(found);
            }
            Ok(_) => {}
            Err(address) => silent.push(address),
        }
    }
    silent.sort();
    Ok(LoginReply::Found {
        humans: humans.into_values().collect(),
        silent,
    })
}

async fn describe(
    net: &crate::hub::Net,
    address: SocketAddr,
) -> Result<Option<FoundHuman>, DaemonError> {
    match find::ask(net, address, &JoinerMessage::DescribeOwn).await {
        Ok(HostMessage::Own {
            group,
            name,
            machines,
        }) => Ok(Some(FoundHuman {
            group,
            name,
            machines,
            address,
        })),
        Err(error @ DaemonError::Net(NetError::Unreachable)) => Err(error),
        // Nobody has a password there, or murmur is too old to know of it.
        _ => Ok(None),
    }
}

/// Goes to the group at an address. What this machine has of its own stays: its rooms
/// come along, and get the password from there. So whoever asks shows the one of now. Any
/// program could bring a password that it chose itself.
pub(super) async fn join(
    house: &Arc<House>,
    through: SocketAddr,
    machine: Label,
    (password, current): (Secret, Option<Secret>),
    compared: &Compared,
) -> Result<(), DaemonError> {
    let _alone = house.own.alone.lock().await;
    let old = password::present(house, current).await?;
    let net = house.first().net.clone();
    let found = timeout(SEARCH_TIMEOUT, describe(&net, through)).await;
    let found = found.map_err(|_| NetError::Unreachable)??;
    let group = found.ok_or(OwnError::NobodyThere)?.group;
    if house.own.group().and_then(|hub| hub.room_id()) == Some(group) {
        return Err(OwnError::AlreadyThere.into());
    }
    let enter = async |place: Arc<Room>| {
        let name = adopt::NAME
            .parse()
            .map_err(|_| murmur_engine::EngineError::Internal)?;
        let to = (through, (group, name));
        join::log_in(&place.hub, &place.net, to, machine, password).await
    };
    adopt::change_place(house, false, enter).await?;
    if let Some(old) = old {
        compared.note(&old);
    }
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    password::spread(house, &group)?;
    told::refresh(house)
}

/// An invitation for one more machine of the Human.
pub(super) async fn come(room: &Room) -> Result<PeerOwnAnswer, DaemonError> {
    let Reply::Invited { code, .. } = invite::issue(room, None, true).await? else {
        return Err(EngineError::Internal.into());
    };
    Ok(PeerOwnAnswer::Come(code))
}

/// Whether the same attempt can work a few seconds later. Many machines can ask one at the
/// same time, and it can itself just go to another group.
pub(super) fn is_over_soon(error: &DaemonError) -> bool {
    match error {
        DaemonError::NoRoom
        | DaemonError::Net(_)
        | DaemonError::JoinIncomplete
        | DaemonError::NotOffered
        | DaemonError::Pair(PairError::Throttled { .. })
        | DaemonError::Invitation(InvitationError::Gone) => true,
        error => error.failure().code == DaemonError::NoRoom.failure().code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_passes_by_itself_is_tried_again_at_once() {
        let throttled = PairError::Throttled {
            retry_after_secs: 2,
        };
        for error in [
            DaemonError::NoRoom,
            DaemonError::JoinIncomplete,
            InvitationError::Gone.into(),
            throttled.into(),
        ] {
            assert!(is_over_soon(&error), "{error:?}");
        }
        for error in [
            OwnError::OtherPassword.into(),
            DaemonError::from(PairError::Rejected),
            EngineError::Internal.into(),
        ] {
            assert!(!is_over_soon(&error), "{error:?}");
        }
    }
}
