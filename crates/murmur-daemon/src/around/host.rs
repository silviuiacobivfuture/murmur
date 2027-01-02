//! Answers people on the net who share no room with this Human. Nothing here gives
//! anybody anything: it shows what the Human turned on, notes requests, and hands out an
//! invitation once the Human said yes, to the machine that asked and to no other.

use std::{net::SocketAddr, sync::Arc};

use murmur_core::MachineId;
use murmur_engine::{EngineError, KnockState, Knocked};
use murmur_proto::{
    Activity, EntryId, HostMessage, Knock, KnockWant, MAX_ROOM_ABOUT, NetAnswer, NetQuestion,
    NetRoom, Reply, Secret, decode, encode,
};

use super::{cancel, home, invitation};
use crate::{
    DaemonError,
    house::{House, Room, hex},
    hub::{Active, lock, now},
    invite, nets,
};

/// Longer than any question of a murmur.
const MAX_QUESTION: usize = 16 * 1024;
/// The invitations that were given for a yes. Not shared, as the invitations.
const GIVEN: &str = "knock_codes";

/// By the request. Without a code, one was begun and may be lost.
type Given = Vec<(EntryId, Option<String>)>;

/// Who asks, as far as it is certain.
struct Asker {
    machine: MachineId,
    address: SocketAddr,
}

pub(crate) async fn answer(
    house: &House,
    (machine, address): (MachineId, SocketAddr),
    is_own: bool,
    question: &str,
) -> HostMessage {
    // The own machines have other ways.
    if is_own || question.len() > MAX_QUESTION {
        return HostMessage::Nothing;
    }
    let asker = Asker { machine, address };
    let said = match serde_json::from_str(question) {
        Ok(NetQuestion::Who) => who(house),
        Ok(NetQuestion::Knock(knock)) => take(house, &asker, knock).await.ok(),
        Ok(NetQuestion::Back { nonce }) => back(house, &asker, &nonce).await,
        Err(_) => None,
    };
    let said = said.and_then(|said| serde_json::to_string(&said).ok());
    said.map_or(HostMessage::Nothing, HostMessage::Net)
}

fn who(house: &House) -> Option<NetAnswer> {
    let name = lock(&house.around.kept).name.clone();
    let shown = |room: &Arc<Room>| {
        if !nets::may_offer(&room.hub) {
            return None;
        }
        let shown = room.hub.with(|active| {
            let engine = &active.engine;
            let mut about = engine.room_settings().purpose.text.clone();
            about.truncate(about.floor_char_boundary(MAX_ROOM_ABOUT));
            Ok::<_, DaemonError>(engine.is_room_shown().then(|| NetRoom {
                id: hex(&active.enrolment.room),
                name: active.room_name(),
                about,
                owner: engine.human_name(None),
            }))
        });
        shown.ok().flatten()
    };
    let rooms: Vec<_> = house.rooms().iter().filter_map(shown).collect();
    // Somebody who shows nothing is not told apart from somebody without murmur.
    (name.is_some() || !rooms.is_empty()).then_some(NetAnswer::Person { name, rooms })
}

/// The room in which this machine's request was noted.
fn noted(house: &House, asker: &Asker, nonce: &str) -> Option<(Arc<Room>, Knocked)> {
    house.rooms().into_iter().find_map(|room| {
        let found = room.hub.with(|active| {
            let found = active.engine.knock_of(nonce, asker.machine, now());
            Ok::<_, DaemonError>(found)
        });
        Some((room, found.ok()??))
    })
}

fn is_blocked(house: &House, source: &str) -> bool {
    house.rooms().iter().any(|room| {
        let blocked =
            |active: &mut Active| Ok::<_, DaemonError>(active.engine.is_source_blocked(source));
        room.hub.with(blocked).unwrap_or_default()
    })
}

async fn take(house: &House, asker: &Asker, knock: Knock) -> Result<NetAnswer, DaemonError> {
    let _alone = house.around.taking.lock().await;
    if let Some((room, found)) = noted(house, asker, &knock.nonce) {
        return outcome(house, &room, found).await;
    }
    let source = house.network.source(asker.address).await;
    if is_blocked(house, &source) {
        return Ok(NetAnswer::Busy);
    }
    let room = match &knock.want {
        KnockWant::Join { room: wanted } => {
            let mut rooms = house.rooms().into_iter();
            let room = rooms.find(|room| {
                let id = room.hub.room_id();
                id.is_some_and(|id| hex(&id) == *wanted) && nets::may_offer(&room.hub)
            });
            let Some(room) = room else {
                return Ok(NetAnswer::Gone);
            };
            let (is_shown, is_free) = room.hub.with(|active| {
                let is_free =
                    active.engine.is_human_name_free(&knock.name) && !is_invited(active, &knock);
                Ok::<_, DaemonError>((active.engine.is_room_shown(), is_free))
            })?;
            match (is_shown, is_free) {
                (true, true) => room,
                (true, false) => return Ok(NetAnswer::NameTaken),
                (false, _) => return Ok(NetAnswer::Gone),
            }
        }
        KnockWant::Agent { code, .. } => {
            let is_shown = lock(&house.around.kept).name.is_some();
            match home(house) {
                Some(room) if is_shown && invitation(code).is_ok() => room,
                _ => return Ok(NetAnswer::Gone),
            }
        }
    };
    let (from, hub) = (asker.machine, &room.hub);
    match hub.update(|engine| engine.take_knock(knock, from, source, now())) {
        Ok(_) => {
            hub.tell(Activity::StatusChanged);
            Ok(NetAnswer::Waits)
        }
        Err(DaemonError::Engine(EngineError::KnockBusy)) => Ok(NetAnswer::Busy),
        Err(error) => Err(error),
    }
}

/// Another invitation for the same name would end that one.
fn is_invited(active: &Active, knock: &Knock) -> bool {
    let open = invite::list(active);
    open.iter()
        .any(|one| one.human.as_ref() == Some(&knock.name))
}

async fn outcome(
    house: &House,
    room: &Arc<Room>,
    found: Knocked,
) -> Result<NetAnswer, DaemonError> {
    Ok(match &found.state {
        KnockState::Waits => NetAnswer::Waits,
        KnockState::Expired => NetAnswer::Expired,
        KnockState::Back => NetAnswer::Gone,
        KnockState::No(why) => {
            // Another machine said yes at the same time.
            withdraw(room, &found)?;
            NetAnswer::No { why: why.clone() }
        }
        KnockState::Yes if is_blocked(house, &found.source) => {
            withdraw(room, &found)?;
            NetAnswer::Busy
        }
        KnockState::Yes => match found.knock.want {
            KnockWant::Agent { .. } => NetAnswer::Coming,
            KnockWant::Join { .. } => give(room, &found).await?,
        },
    })
}

fn given(active: &Active) -> Result<Given, DaemonError> {
    let stored = active.engine.setting(GIVEN)?;
    Ok(stored
        .and_then(|bytes| decode(&bytes).ok())
        .unwrap_or_default())
}

fn save(active: &Active, all: &Given) -> Result<(), DaemonError> {
    let bytes = encode(all).map_err(|_| EngineError::Internal)?;
    Ok(active.engine.set_setting(GIVEN, &bytes)?)
}

/// The invitation for a yes, which is made once. Asking again gives the same one, and it
/// lets one machine in, so an old yes is worth nothing after it was used.
async fn give(room: &Arc<Room>, found: &Knocked) -> Result<NetAnswer, DaemonError> {
    let hub = &room.hub;
    let begun = hub.with(|active| {
        let mut all = given(active)?;
        if let Some((_, code)) = all.iter().find(|(id, _)| *id == found.id) {
            return Ok(Err(code.clone().map_or(NetAnswer::Expired, |code| {
                NetAnswer::Come { code: Secret(code) }
            })));
        }
        let name = &found.knock.name;
        if !active.engine.is_human_name_free(name) || is_invited(active, &found.knock) {
            return Ok(Err(NetAnswer::NameTaken));
        }
        // Before it is made, so that a crash cannot lead to two.
        all.push((found.id, None));
        save(active, &all)?;
        Ok::<_, DaemonError>(Ok(()))
    })?;
    if let Err(answer) = begun {
        return Ok(answer);
    }
    let made = invite::issue(room, Some(found.knock.name.clone()), false).await;
    let code = match &made {
        Ok(Reply::Invited { code, .. }) => Some(code.clone()),
        _ => None,
    };
    hub.with(|active| {
        let mut all = given(active)?;
        all.retain(|(id, _)| *id != found.id);
        // Without one, the next question tries again.
        if let Some(code) = &code {
            all.push((found.id, Some(code.0.clone())));
        }
        save(active, &all)
    })?;
    made?;
    Ok(code.map_or(NetAnswer::Waits, |code| NetAnswer::Come { code }))
}

/// Takes back what a yes gave, if it gave something.
fn withdraw(room: &Room, found: &Knocked) -> Result<(), DaemonError> {
    let was_given = room.hub.with(|active| {
        let mut all = given(active)?;
        let one = all
            .iter_mut()
            .find(|(id, code)| *id == found.id && code.is_some());
        let Some((_, code)) = one else {
            return Ok(false);
        };
        *code = None;
        save(active, &all)?;
        Ok::<_, DaemonError>(true)
    })?;
    if was_given {
        cancel(&room.hub, &found.knock.name);
    }
    Ok(())
}

async fn back(house: &House, asker: &Asker, nonce: &str) -> Option<NetAnswer> {
    let _alone = house.around.taking.lock().await;
    let (room, found) = noted(house, asker, nonce)?;
    if matches!(found.state, KnockState::Waits | KnockState::Yes) {
        let noted = room.hub.update(|engine| engine.knock_back(found.id, now()));
        noted.ok()?;
        withdraw(&room, &found).ok()?;
        room.hub.tell(Activity::StatusChanged);
    }
    Some(NetAnswer::Gone)
}
