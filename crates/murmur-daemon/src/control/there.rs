//! What another machine of the Human asks of this one. `human::far` let it in: it is a
//! member and belongs to the same Human.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_proto::{
    Area, ArrangeAsk, ControlKind, ControlReply, DefaultsAsk, DriveAsk, Errand, FirstPin,
    Invitation, LocalAsk, NetChange, PeerControl, READS, Reply, Request, Secret,
};

use super::{again, look, moves, permit, stream, trial};
use crate::{
    ControlError, DaemonError, InvitationError,
    clients::By,
    defaults::{self, Kind},
    drive::{self, Yes},
    entering,
    house::{House, Room},
    hub::Hub,
    human::{self, Shown},
    join::Brought,
    login::Compared,
    requests::After,
    web, work,
};

/// What there is to do in which room once the answer is on its way.
pub(crate) type Next = Option<(Arc<Room>, After)>;

pub(crate) async fn answer(
    house: &House,
    hub: &Arc<Hub>,
    asker: MachineId,
    ask: PeerControl,
    shown: &Shown<'_>,
) -> Result<(ControlReply, Next), DaemonError> {
    let mut rooms = house.rooms().into_iter();
    let shared = rooms.find(|room| Arc::ptr_eq(&room.hub, hub));
    let shared = shared.ok_or(DaemonError::NoRoom)?;
    match ask {
        PeerControl::Look { room } => {
            let room = other_room(house, &shared, room.as_deref())?;
            Ok((look::settings(house, &room, hub).await?, None))
        }
        PeerControl::Permits => {
            let machines = vec![permit::own(hub)?];
            Ok((ControlReply::Permits { machines }, None))
        }
        PeerControl::Streams(of) => Ok((stream::answer(house, hub, None, &of).await?, None)),
        PeerControl::Press { act, of } => {
            Ok((stream::answer(house, hub, Some(act), &of).await?, None))
        }
        PeerControl::Keep { id } => {
            trial::keep(house, &id, Some(asker))?;
            Ok((done(Reply::Done), None))
        }
        PeerControl::Do(errand) => carry_out(house, &shared, asker, *errand, shown).await,
        PeerControl::Bring {
            invitation,
            name,
            verifier,
        } => {
            allowed(hub, shown).await?;
            murmur_pair::Verifier::from_bytes(&verifier)?;
            let invitation: Invitation =
                invitation.0.parse().map_err(|_| InvitationError::Invalid)?;
            let brought = Brought {
                proven: Some(verifier),
                before: None,
            };
            entering::accept(house, (invitation, Some(brought)), name, true).await?;
            Ok((done(Reply::Done), None))
        }
    }
}

fn done(answer: Reply) -> ControlReply {
    ControlReply::Done {
        answer: Box::new(answer),
    }
}

/// The Human said yes for this machine, and is behind this very request.
async fn allowed(hub: &Hub, shown: &Shown<'_>) -> Result<(), DaemonError> {
    human::require(hub, Area::Control)?;
    human::decides(hub, Area::Control, shown).await
}

/// The room that is meant. Everything here shows no more than machines tell anyway.
pub(super) fn other_room(
    house: &House,
    shared: &Arc<Room>,
    typed: Option<&str>,
) -> Result<Arc<Room>, DaemonError> {
    typed.map_or_else(|| Ok(shared.clone()), |typed| house.find(typed))
}

async fn carry_out(
    house: &House,
    shared: &Arc<Room>,
    asker: MachineId,
    errand: Errand,
    shown: &Shown<'_>,
) -> Result<(ControlReply, Next), DaemonError> {
    let Errand {
        change,
        room,
        sure,
        sealed,
    } = errand;
    let kind = change.control().ok_or(ControlError::NotOffered)?;
    if kind != ControlKind::Reads {
        allowed(&shared.hub, shown).await?;
    }
    let room = other_room(house, shared, room.as_deref())?;
    if let Request::Drive(ask) = &change {
        // An agent is named in the room that both machines are in.
        if !Arc::ptr_eq(&room, shared) {
            return Err(ControlError::NotOffered.into());
        }
        // It tells what came of commands, so it needs what the work of an agent needs.
        if matches!(ask, DriveAsk::Look { .. }) && work::may_ask(&shared.hub, asker).is_err() {
            return Err(ControlError::NoPin.into());
        }
    }
    // The PIN of one room is no way around that of another one.
    if kind != ControlKind::Reads {
        agrees(shared, &room)?;
    }
    if let Request::Arrange(ArrangeAsk::MoveAgent { to, .. }) = &change {
        agrees(shared, &house.find(to)?)?;
    }
    if !sure && matches!(kind, ControlKind::Cuts | ControlKind::Tries) {
        let lines = warnings(house, &room, &change, Arc::ptr_eq(&room, shared))?;
        return Ok((ControlReply::Warns { lines }, None));
    }
    let answer = match change {
        Request::ChangeNets { change, .. } => {
            let (reply, after) = trial::begin(house, &room.hub, &change, Some(asker)).await?;
            return Ok((reply, Some((room, after))));
        }
        Request::CreateRoom {
            room: name,
            machine,
            pin,
            ..
        } => {
            // A secret in it would have travelled.
            let default = pin == FirstPin::Default;
            let protection = defaults::sealed(house, sealed, default).await?;
            entering::create(house, name, machine, true, protection).await?;
            Reply::Done
        }
        Request::AcceptInvitation {
            code, machine, own, ..
        } => {
            let invitation: Invitation = code.0.parse().map_err(|_| InvitationError::Invalid)?;
            if invitation.is_own && !own {
                return Err(InvitationError::JoinsInviter.into());
            }
            entering::accept(house, (invitation, None), machine, true).await?;
            Reply::Done
        }
        Request::EnableAgent {
            claude_session,
            name,
            ..
        } => moves::enable(house, (shared, &room), &claude_session, name).await?,
        Request::Defaults(ask @ (DefaultsAsk::Password { .. } | DefaultsAsk::Pin { .. })) => {
            let (kind, new) = match ask {
                DefaultsAsk::Pin { .. } => (Kind::Pin, sealed.pin),
                _ => (Kind::Password, sealed.password),
            };
            // Here the one of now shows the Human. It must not travel, so the password
            // of the room stands in for it.
            if defaults::is_set(house, kind)? && !shown.is_password() {
                return Err(human::password_missing(&shared.hub, Area::Control)?);
            }
            defaults::put(house, kind, new).await?;
            Reply::Done
        }
        // It is carried out once the answer is there, see `clients::carry_on`.
        Request::Leave => return Ok((done(Reply::Done), Some((room, After::Forget)))),
        // Only here is known whether the password came with it, or only the PIN.
        Request::Drive(DriveAsk::Change {
            agent,
            change,
            sure,
            ..
        }) => {
            let yes = match sure {
                true => Yes::Far {
                    is_password: shown.is_password(),
                },
                false => Yes::Asked,
            };
            Reply::Drive(drive::change(house, &room.hub, &agent, *change, yes).await?)
        }
        change => {
            let by = By {
                is_page: false,
                is_proven: true,
                gave_pin: true,
                is_in: true,
                is_agent: false,
                pin: None::<Secret>,
                reads: READS,
                compared: Compared::default(),
            };
            let (answer, after) = again(house, &room, change, by).await?;
            return Ok((done(answer), Some((room, after))));
        }
    };
    Ok((done(answer), None))
}

/// The PIN of the shared room says nothing in another one, which must have its own yes.
pub(super) fn agrees(shared: &Arc<Room>, room: &Arc<Room>) -> Result<(), DaemonError> {
    if Arc::ptr_eq(room, shared) || !web::has_pin(&room.hub)? {
        return Ok(());
    }
    let is_open = |active: &mut crate::hub::Active| human::is_open(&active.engine, Area::Control);
    match room.hub.with(is_open)? {
        true => Ok(()),
        false => {
            let (_, name) = room.hub.room().ok_or(DaemonError::NoRoom)?;
            Err(ControlError::OtherRoom(name.to_string()).into())
        }
    }
}

/// What the Human should know before it happens.
pub(super) fn warnings(
    house: &House,
    room: &Room,
    change: &Request,
    is_way: bool,
) -> Result<Vec<String>, DaemonError> {
    let hub = &room.hub;
    let this = human::own_name(hub);
    let mut lines = Vec::new();
    match change {
        Request::Leave => {
            let (_, name) = hub.room().ok_or(DaemonError::NoRoom)?;
            lines.push(format!(
                "{this} deletes the history, files and keys of the room {name}."
            ));
            let machines =
                hub.with(|active| Ok::<_, DaemonError>(active.engine.machines().len()))?;
            if machines < 2 {
                lines.push("No other machine is in it, so the room itself is lost too.".into());
            } else if is_way {
                lines.push(format!(
                    "You reach {this} through this room. After this, only {this} itself can \
                     join it again."
                ));
            }
        }
        Request::SetWeb { .. } => lines.push(
            "No phone and no browser can open murmur after this. You turn the page on again at \
             one of your computers."
                .into(),
        ),
        Request::ChangeNets {
            change: NetChange::Use { net },
            ..
        } => {
            lines.push(format!(
                "{this} moves to the net {net}. All its connections end for a moment."
            ));
            lines.push(format!(
                "If this machine cannot reach {this} there within {} minutes, {this} goes back \
                 by itself.",
                murmur_proto::TRY_SECONDS / 60
            ));
        }
        Request::Local(LocalAsk::Restart) => lines.push(format!(
            "murmur starts again on {this}. It is away for some seconds. Agents there go on."
        )),
        Request::Local(LocalAsk::Rollback) => {
            lines.push(format!(
                "{this} goes back to the version of murmur before its last update."
            ));
            lines.push(format!(
                "Messages wait until your machines have the same version again. To update {this} \
                 from here, run `murmur update --machine {this}`."
            ));
            lines.extend(plane_ends(house));
        }
        Request::Local(LocalAsk::AtLogin { enabled: false }) => {
            lines.push(format!(
                "murmur goes on now on {this}. This does not stop it."
            ));
            lines.push(format!(
                "After the next login there, murmur does not start by itself. {this} is away \
                 until somebody runs `murmur service start` on it."
            ));
        }
        Request::Local(LocalAsk::Repair) => lines.push(format!(
            "murmur repairs on {this} what needs no answer from you. It can set up the \
             shortcuts, start with the computer, and start again."
        )),
        _ => {}
    }
    Ok(lines)
}

/// The rooms here that lose Plane if this machine goes back.
fn plane_ends(house: &House) -> Option<String> {
    let rooms = house.rooms().into_iter().filter_map(|room| {
        let name = room.hub.with(|active| {
            let has = active.engine.allowed_plane().is_some();
            Ok::<_, DaemonError>(has.then(|| active.room_name().to_string()))
        });
        name.ok().flatten()
    });
    let rooms: Vec<_> = rooms.collect();
    let hub = &house.first().hub;
    let before = hub.with(|active| {
        let before = active.engine.own_version_before();
        Ok::<_, DaemonError>(before.map(str::to_owned))
    });
    murmur_proto::plane_ends(&rooms, before.ok().flatten().as_deref())
}
