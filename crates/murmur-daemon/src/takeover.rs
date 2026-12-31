//! Moves the main machine, or where new leads start, if the Human accepts it.
//!
//! Asking is not accepting. The holder and the receiver each need an answer
//! that was given there, in a window or terminal. One given on the page counts
//! for both, but only if the machine that signed it serves the page. The holder
//! decides, writes the choice, and closes the request.
//!
//! - `rule`: what becomes of a request, as a function of what is known.
//! - `state`: what this machine knows about each open request.
//! - `moving`: what follows once it was accepted.
//! - `place`: that nobody else takes from this machine that new leads start here.

mod moving;
mod place;
mod rule;
mod state;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_engine::{Asked, EngineError};
use murmur_proto::{EndedRequest, EntryId, Role, RoleEnd, RoleRequest};

pub(crate) use self::{rule::Place, state::State};
use self::{
    rule::Stage,
    state::{counts, is_able},
};
use crate::{
    DaemonError, RoleError,
    house::House,
    hub::{Active, Hub, lock, now},
    main_role::{self, Reach, reach},
    plane, versions, web,
};

/// Several things often change at once.
const TOGETHER: Duration = Duration::from_millis(50);
const ROLES: [Role; 2] = [Role::Main, Role::Lead];

/// On the holder: ends requests that are refused, too old, or overtaken, moves
/// the role once both sides are there, and closes the request as done when the
/// receiver reports in through its facts.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        lock(&house.takeover.0).wake(house.timing.asleep);
        let mut due = Instant::now() + house.timing.look;
        for room in house.rooms() {
            let hub = &room.hub;
            if !hub.is_in_room() {
                continue;
            }
            if let Err(error) = look(&house, hub).await {
                hub.problem(&error);
            }
            let next = lock(&house.takeover.0).due(hub.key.id(), &house.timing);
            due = next.map_or(due, |next| due.min(next));
        }
        tokio::select! {
            () = tokio::time::sleep_until(due.into()) => {}
            _ = changes.changed() => tokio::time::sleep(TOGETHER).await,
        }
    }
}

async fn look(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    place::look(house, hub)?;
    for role in ROLES {
        moving::look(house, hub, role).await?;
    }
    let own = hub.key.id();
    let open = hub.with(|active| {
        let open = active.engine.roles_asked();
        let mut state = lock(&house.takeover.0);
        state.begin(own, &open);
        let stages = open.into_iter().map(|asked| {
            let stage = state.stage(house, hub, active, &asked);
            (asked, stage)
        });
        Ok::<_, DaemonError>(stages.collect::<Vec<_>>())
    })?;
    for (asked, stage) in open {
        let is_moving = |request: Option<EntryId>| {
            let state = lock(&house.takeover.0);
            let moving = state.moving.get(&(own, asked.role));
            moving.is_some_and(|moving| request.is_none_or(|id| moving.request == id))
        };
        match stage {
            // `moving` closes that one.
            _ if is_moving(Some(asked.id)) => {}
            Stage::Over(end) if own == asked.holder => {
                // It moved, and then this machine started again.
                let is_done = asked.moved == Some(asked.to);
                close(hub, asked.id, if is_done { RoleEnd::Done } else { end });
            }
            // The holder closes it, unless it is gone for good.
            Stage::Over(_)
                if own == asked.id.author
                    && (is_forgotten(house, &asked)
                        || lock(&house.takeover.0).is_alone(own, asked.id)) =>
            {
                close(hub, asked.id, RoleEnd::Withdrawn);
            }
            Stage::Open {
                judge,
                is_accepted: true,
            } if judge.machine == own && !is_moving(None) && can_take(hub, &asked) => {
                match moving::begin(house, hub, &asked) {
                    // Answered or closed in this very moment.
                    Err(DaemonError::Engine(EngineError::RequestEnded)) => {}
                    begun => begun?,
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Longer ago than anybody can still answer it.
fn is_forgotten(house: &House, asked: &Asked) -> bool {
    let limit = house.timing.role_request + house.timing.missing;
    u128::from(now().saturating_sub(asked.since)) >= limit.as_millis()
}

fn close(hub: &Hub, request: EntryId, how: RoleEnd) {
    let closed = hub.update(|engine| engine.close_role(request, how, now()));
    match closed {
        // Somebody else ended it, or this machine stood in and may not. All see
        // for themselves that it is over.
        Ok(())
        | Err(DaemonError::Engine(EngineError::RequestEnded | EngineError::NotInRequest)) => {}
        Err(error) => hub.problem(&error),
    }
}

/// Whether the receiver is there and can do the work.
fn can_take(hub: &Hub, asked: &Asked) -> bool {
    check_receiver(hub, asked.role, asked.to, None).is_ok()
}

/// Whether a machine is there and knows of roles.
fn check(hub: &Hub, machine: MachineId, away: RoleError) -> Result<(), RoleError> {
    if machine == hub.key.id() {
        return Ok(());
    }
    match reach(hub, machine) {
        Reach::Direct(Some(_)) | Reach::Through(Some(_)) => Ok(()),
        Reach::Direct(None) => Err(match away {
            RoleError::HolderAway(name) | RoleError::ReceiverAway(name) => {
                RoleError::Outdated(name)
            }
            other => other,
        }),
        Reach::Gone | Reach::Silent | Reach::Through(None) => Err(away),
    }
}

fn check_receiver(
    hub: &Hub,
    role: Role,
    to: MachineId,
    name: Option<&Label>,
) -> Result<(), DaemonError> {
    let name = name.cloned().or_else(|| hub.machine_name(to));
    let name = name.ok_or(EngineError::Internal)?;
    check(hub, to, RoleError::ReceiverAway(name.clone()))?;
    match role == Role::Lead || is_able(hub, to) {
        true => Ok(()),
        false => Err(RoleError::Unable(name).into()),
    }
}

/// How the requests of the last day ended, for the Human who did not see it.
pub(crate) fn ended(active: &Active) -> Vec<EndedRequest> {
    const SHOWN: u64 = 24 * 60 * 60 * 1000;
    let engine = &active.engine;
    let since = now().saturating_sub(SHOWN);
    let machines = engine.machines();
    let mut ended: Vec<_> = engine
        .roles_ended()
        .into_iter()
        .filter(|one| one.at >= since)
        .filter_map(|one| {
            Some(EndedRequest {
                id: one.id,
                role: one.role,
                to: machines.iter().find(|(id, _)| *id == one.to)?.1.clone(),
                how: one.how,
                at: one.at,
            })
        })
        .collect();
    ended.sort_by_key(|one| std::cmp::Reverse(one.at));
    ended
}

/// Open requests that concern this Human, for screens.
pub(crate) fn requests(house: &House, hub: &Hub, active: &Active) -> Vec<RoleRequest> {
    let engine = &active.engine;
    let own = engine.id();
    let mut state = lock(&house.takeover.0);
    if !state.has_begun(own) {
        return Vec::new();
    }
    let machines = engine.machines();
    let name = |id: MachineId| {
        let found = machines.iter().find(|(machine, _)| *machine == id);
        found.map(|(_, name)| name.clone())
    };
    let show = |asked: Asked| {
        let moving = state.moving.get(&(own, asked.role));
        let is_moving = moving.is_some_and(|moving| moving.request == asked.id);
        let (judge, is_accepted) = match state.stage(house, hub, active, &asked) {
            _ if is_moving => (None, true),
            Stage::Over(_) => return None,
            Stage::Unclear => (None, false),
            Stage::Open { judge, is_accepted } => (Some(judge), is_accepted),
        };
        let said = match own {
            id if id == asked.holder => Some(asked.by_holder),
            id if id == asked.to => Some(asked.by_receiver),
            _ => None,
        };
        let is_open = !is_accepted;
        let is_page = |judge| counts(house, hub, &asked, judge, own);
        Some(RoleRequest {
            id: asked.id,
            role: asked.role,
            from: name(asked.id.author)?,
            holder: name(asked.holder)?,
            to: name(asked.to)?,
            at: asked.since,
            holder_accepted: is_accepted || asked.by_holder == Some(true),
            receiver_accepted: is_accepted || asked.by_receiver == Some(true),
            // Without the holder, an answer for one side decides nothing.
            is_side: is_open && said == Some(None) && !judge.is_some_and(|judge| judge.alone),
            is_page: is_open && judge.is_some_and(is_page),
            holder_away: judge.is_some_and(|judge| judge.alone),
        })
    };
    engine.roles_asked().into_iter().filter_map(show).collect()
}

/// Records a request. All three machines must be connected and know of roles,
/// unless the holder is away and was replaced.
pub(crate) fn ask(house: &House, hub: &Hub, role: Role, to: &Label) -> Result<(), DaemonError> {
    let here = hub;
    // The main machine is the same in all rooms, and belongs to the PIN of
    // the one that keeps the page.
    let page = match role {
        Role::Main => Some(web::home(house, hub)?),
        Role::Lead => None,
    };
    let hub = page.as_deref().unwrap_or(hub);
    let (place, receiver, is_waiting) = hub.with(|active| {
        let engine = &active.engine;
        let machines = engine.machines();
        let found = machines.iter().find(|(_, known)| known == to);
        let (receiver, _) = found.ok_or_else(|| EngineError::UnknownMachine(to.clone()))?;
        if !engine.is_same_human(*receiver) || role == Role::Lead && !engine.is_owners() {
            return Err(DaemonError::from(RoleError::NotYours));
        }
        let open = engine.roles_asked().into_iter();
        let mut state = lock(&house.takeover.0);
        let mut is_waiting = state.moving.contains_key(&(engine.id(), role));
        for asked in open.filter(|asked| asked.role == role) {
            let stage = state.stage(house, hub, active, &asked);
            is_waiting |= !matches!(stage, Stage::Over(_));
        }
        let place = main_role::place(house, hub, active, role);
        Ok((place, *receiver, is_waiting))
    })?;
    let place = place.ok_or_else(|| main_role::nobody(house, hub, role))?;
    let holder = place.holder(receiver);
    let holder = holder.ok_or_else(|| RoleError::Held(to.clone()))?;
    if is_waiting {
        return Err(RoleError::Waiting.into());
    }
    if holder != place.named || !place.is_away {
        let name = hub.machine_name(holder).ok_or(EngineError::Internal)?;
        check(hub, holder, RoleError::HolderAway(name))?;
        versions::require_same(hub, holder)?;
    }
    check_receiver(hub, role, receiver, Some(to))?;
    versions::require_same(hub, receiver)?;
    hub.update(|engine| engine.ask_role(role, holder, receiver, now()))?;
    may_ask_plane(here, role, to)
}

/// Records the Human's answer. `is_page` comes from the connection and never
/// from the request.
pub(crate) fn answer(
    house: &House,
    hub: &Hub,
    request: EntryId,
    allow: bool,
    is_page: bool,
) -> Result<(), DaemonError> {
    let own = hub.key.id();
    let (asked, stage) = find(house, hub, request)?;
    let judge = match stage {
        Stage::Over(RoleEnd::Expired) => return Err(RoleError::Expired.into()),
        Stage::Over(_) => return Err(RoleError::Unknown.into()),
        // It is on its way.
        Stage::Open {
            is_accepted: true, ..
        } => return Ok(()),
        Stage::Open { judge, .. } => Some(judge),
        Stage::Unclear => None,
    };
    let for_both = is_page && judge.is_some_and(|judge| counts(house, hub, &asked, judge, own));
    if allow {
        check_receiver(hub, asked.role, asked.to, None)?;
        let decides = judge.map_or(asked.holder, |judge| judge.machine);
        let name = hub.machine_name(decides).ok_or(EngineError::Internal)?;
        let away = RoleError::HolderAway(name);
        check(hub, decides, away.clone())?;
        for machine in [asked.to, decides] {
            versions::require_same(hub, machine)?;
        }
        // It has to see for itself that this machine serves the page.
        if for_both && decides != own && !matches!(reach(hub, decides), Reach::Direct(_)) {
            return Err(away.into());
        }
    }
    hub.update(|engine| engine.answer_role(request, allow, for_both, now()))?;
    match hub.machine_name(asked.to).filter(|_| allow) {
        Some(name) => may_ask_plane(hub, asked.role, &name),
        None => Ok(()),
    }
}

/// The Human chose the main machine here, so it may have the key of Plane from here.
fn may_ask_plane(hub: &Hub, role: Role, machine: &Label) -> Result<(), DaemonError> {
    match role {
        Role::Main => plane::named(hub, std::slice::from_ref(machine), &[]),
        Role::Lead => Ok(()),
    }
}

/// The machine that asked can take the request back, and so can both sides.
pub(crate) fn cancel(house: &House, hub: &Hub, request: EntryId) -> Result<(), DaemonError> {
    let (asked, stage) = find(house, hub, request)?;
    if matches!(
        stage,
        Stage::Over(_)
            | Stage::Open {
                is_accepted: true,
                ..
            }
    ) {
        return Err(RoleError::Unknown.into());
    }
    let own = hub.key.id();
    if own == asked.to && own != asked.id.author {
        return hub.update(|engine| engine.answer_role(request, false, false, now()));
    }
    hub.update(|engine| engine.close_role(request, RoleEnd::Withdrawn, now()))
}

fn find(house: &House, hub: &Hub, request: EntryId) -> Result<(Asked, Stage), DaemonError> {
    hub.with(|active| {
        let mut open = active.engine.roles_asked().into_iter();
        let asked = open.find(|asked| asked.id == request);
        let mut state = lock(&house.takeover.0);
        let asked = asked.filter(|_| state.has_begun(active.engine.id()));
        let asked = asked.ok_or(RoleError::Unknown)?;
        let stage = state.stage(house, hub, active, &asked);
        Ok::<_, RoleError>((asked, stage))
    })
}
