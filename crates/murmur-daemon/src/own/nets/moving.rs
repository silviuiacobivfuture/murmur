//! Moves a room to another net, and its machines with it. The machine where the Human says
//! yes tells each other one to switch. Each of those goes back by itself unless this one
//! reaches it on the new net, see `control::trial`. So nobody is lost if something fails.
//!
//! What happens is kept on disk, since each switch opens everything again.

use std::{sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_proto::{
    Failure, Knows, MoveFate, MoveState, PeerAnswer, PeerAsked, PeerNet, PeerOwn, PeerOwnAnswer,
    Secret,
};
use tokio::{task::JoinSet, time::timeout};

use super::{
    in_step,
    kept::{Move, Step, keep, kept},
    look, plan,
};
use crate::{
    ControlError, DaemonError, NetsError, OwnError,
    house::House,
    hub::{Hub, lock, now},
    human::{self, Unheard},
    nets,
    own::rooms::room_here,
    requests::After,
};

/// How long a machine may take to say that it switches.
const ASKED: Duration = Duration::from_secs(20);
/// This machine switches at once. If it was stopped meanwhile, nobody waits for ever.
const OWN_SWITCH: u64 = 90_000;
/// A machine goes back at its own time, and the way back takes a moment.
const SPARE: u64 = 15_000;
/// What the second yes is about.
pub(super) struct Asked<'a> {
    pub(super) room: &'a str,
    pub(super) net: &'a Label,
    pub(super) stay: &'a [Label],
    pub(super) mark: &'a str,
}

pub(super) async fn begin(
    house: &House,
    asked: &Asked<'_>,
    password: Secret,
) -> Result<After, DaemonError> {
    let _alone = alone(house)?;
    look(house).await?;
    let plan = plan::plan(house, asked.room, asked.net, asked.stay)?;
    if let Some(error) = plan.blocked {
        return Err(error.into());
    }
    if plan.preview.mark != asked.mark {
        return Err(NetsError::PreviewOld.into());
    }
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let steps = plan.preview.machines.into_iter().zip(plan.keys);
    let steps = steps.map(|(machine, key)| Step {
        machine: key,
        name: machine.name,
        is_this: machine.is_this,
        trial: None,
        was_moved: false,
        state: match machine.fate {
            MoveFate::Moves => MoveState::Moving { until: 0 },
            fate => MoveState::Left(fate),
        },
    });
    let (room, _) = plan.room.hub.room().ok_or(DaemonError::NoRoom)?;
    let new = Move {
        room,
        name: plan.preview.room,
        from: plan.from,
        to: plan.to,
        at: now(),
        is_back: false,
        steps: steps.collect(),
    };
    start(house, &group, new, password).await
}

/// Takes back what `begin` did, with the machines that it moved.
pub(super) async fn back(house: &House, password: Secret) -> Result<After, DaemonError> {
    let _alone = alone(house)?;
    look(house).await?;
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let kept = group.with(|active| kept(&active.engine))?;
    let old = kept.ok_or(NetsError::NothingToTakeBack)?;
    if !old.is_over() {
        return Err(NetsError::Moving.into());
    }
    let to = old.back().cloned().ok_or(NetsError::NothingToTakeBack)?;
    // The others were not moved, or are back already.
    let moved = old.steps.into_iter().filter(|step| step.was_moved);
    let steps = moved.map(|step| Step {
        trial: None,
        was_moved: false,
        state: MoveState::Moving { until: 0 },
        ..step
    });
    let new = Move {
        from: Some(old.to),
        to,
        at: now(),
        is_back: true,
        steps: steps.collect(),
        ..old
    };
    start(house, &group, new, password).await
}

fn alone(house: &House) -> Result<tokio::sync::MutexGuard<'_, ()>, DaemonError> {
    let lock = house.own.nets.moving.try_lock();
    lock.map_err(|_| NetsError::Moving.into())
}

/// Those that are `Moving` get told. This machine comes last, since it could reach nobody
/// after that.
async fn start(
    house: &House,
    group: &Arc<Hub>,
    mut new: Move,
    password: Secret,
) -> Result<After, DaemonError> {
    let (net, name) = new.to.clone();
    let room = room_here(house, new.room)?;
    group.update(|engine| {
        let moving = new.steps.iter().filter(|step| step.is_open());
        for machine in moving.filter_map(|step| step.machine) {
            engine.set_allowed(&net, machine, true, now())?;
        }
        engine.set_allowed(&net, engine.id(), true, now())
    })?;
    in_step(house, true)?;
    room.hub
        .update(|engine| engine.move_room_to(net.clone(), now()))?;
    let mut asked = JoinSet::new();
    for (index, step) in new.steps.iter().enumerate() {
        let (Some(machine), false, true) = (step.machine, step.is_this, step.is_open()) else {
            continue;
        };
        let (group, password) = (group.clone(), password.clone());
        let switch = PeerNet::Switch {
            net: net.clone(),
            name: name.clone(),
            room: new.room,
        };
        asked.spawn(async move { (index, tell(&group, machine, switch, password).await) });
    }
    for (index, (state, trial)) in asked.join_all().await {
        if let Some(step) = new.steps.get_mut(index) {
            step.was_moved = trial.is_some();
            (step.state, step.trial) = (state, trial);
        }
    }
    let is_there = lock(&group.active_net).as_ref() == Some(&net);
    let mut follows = false;
    for step in new.steps.iter_mut().filter(|step| step.is_this) {
        if step.is_open() && !is_there {
            (follows, step.was_moved) = (true, true);
            step.state = MoveState::Moving {
                until: now() + OWN_SWITCH,
            };
        } else if step.is_open() {
            step.state = MoveState::There;
        }
    }
    keep(group, &new)?;
    house.own.nets.began.notify_one();
    Ok(match follows {
        true => After::Follow,
        false => After::Nothing,
    })
}

async fn tell(
    group: &Hub,
    machine: MachineId,
    switch: PeerNet,
    password: Secret,
) -> (MoveState, Option<String>) {
    let asked = PeerAsked::Own(PeerOwn::Net(switch));
    let shown = Some((Knows::Password, password));
    match timeout(ASKED, human::ask(group, machine, &asked, shown)).await {
        Ok(Ok(PeerAnswer::Own(PeerOwnAnswer::Switches { id, seconds }))) => {
            let until = now() + seconds * 1000;
            (MoveState::Moving { until }, Some(id))
        }
        Ok(Ok(PeerAnswer::Own(PeerOwnAnswer::Done))) => (MoveState::There, None),
        Ok(Ok(_)) => {
            let error = DaemonError::from(murmur_net::NetError::Incompatible);
            (MoveState::Refused(Failure::from(&error)), None)
        }
        Ok(Err(Unheard::Other(error))) => (MoveState::Refused(error.failure()), None),
        // If it switched all the same, it goes back.
        Ok(Err(Unheard::Away)) | Err(_) => (MoveState::Left(MoveFate::Off), None),
    }
}

/// This machine switches, after the answer to the Human is on its way.
pub(crate) async fn follow(house: Arc<House>) {
    let Some(group) = house.own.group() else {
        return;
    };
    let Ok(Some(mut kept)) = group.with(|active| kept(&active.engine)) else {
        return;
    };
    let switched = nets::switch(&group, &kept.to.1).await;
    let state = match &switched {
        Ok(_) => MoveState::There,
        Err(error) => {
            group.problem(error);
            // The others go back too, since nobody reaches them there.
            if let Err(error) = room_stays(&house, &kept) {
                group.problem(&error);
            }
            MoveState::Refused(error.failure())
        }
    };
    for step in kept.steps.iter_mut().filter(|step| step.is_this) {
        step.was_moved = switched.is_ok();
        step.state = state.clone();
    }
    if let Err(error) = keep(&group, &kept) {
        group.problem(&error);
    }
    if matches!(switched, Ok(true)) {
        house.reopen.notify_one();
    }
}

fn room_stays(house: &House, kept: &Move) -> Result<(), DaemonError> {
    let Some((from, _)) = &kept.from else {
        return Ok(());
    };
    let room = room_here(house, kept.room)?;
    room.hub
        .update(|engine| engine.move_room_to(from.clone(), now()))
}

/// Tells the machines that arrived to stay. Returns whether some are still on their way.
pub(super) async fn go_on(house: &House) -> Result<bool, DaemonError> {
    let Some(group) = house.own.group() else {
        return Ok(false);
    };
    // One that begins now writes all of it.
    let Ok(_alone) = house.own.nets.moving.try_lock() else {
        return Ok(true);
    };
    let Some(before) = group.with(|active| kept(&active.engine))? else {
        return Ok(false);
    };
    if before.is_over() {
        return Ok(false);
    }
    let is_there = lock(&group.active_net).as_ref() == Some(&before.to.0);
    let mut kept = before.clone();
    for step in &mut kept.steps {
        let MoveState::Moving { until } = step.state else {
            continue;
        };
        let arrived = match (&step.trial, step.machine) {
            _ if step.is_this => is_there.then_some(MoveState::There),
            (Some(id), Some(machine)) if is_there => confirm(&group, machine, id).await,
            _ => None,
        };
        let is_late = now() > until + SPARE;
        step.state = match arrived {
            Some(state) => state,
            None if is_late => MoveState::WentBack,
            None => continue,
        };
        step.was_moved = step.state == MoveState::There;
    }
    if kept != before {
        // `follow` may have written meanwhile how this machine did.
        let newest = group.with(|active| super::kept::kept(&active.engine))?;
        if newest.as_ref() == Some(&before) {
            keep(&group, &kept)?;
        }
    }
    Ok(!kept.is_over())
}

/// `None` if it has to be asked again.
async fn confirm(group: &Hub, machine: MachineId, id: &str) -> Option<MoveState> {
    let asked = PeerAsked::Own(PeerOwn::Net(PeerNet::Keep { id: id.to_owned() }));
    let answer = timeout(ASKED, human::ask(group, machine, &asked, None)).await;
    arrived(answer.ok()?)
}

/// What a machine says that is asked over the new net, and so is on it. If it tries no net
/// any more, it was told to stay before, and only its answer got lost.
fn arrived<T>(answer: Result<T, Unheard>) -> Option<MoveState> {
    match answer {
        Ok(_) => Some(MoveState::There),
        Err(Unheard::Other(error)) => {
            let over = DaemonError::from(ControlError::NoTrial).failure().code;
            (error.failure().code == over).then_some(MoveState::There)
        }
        Err(Unheard::Away) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_whose_first_answer_got_lost_did_not_go_back() {
        let refused = |error: ControlError| Err::<(), _>(Unheard::Other(error.into()));
        assert_eq!(arrived(Ok(())), Some(MoveState::There));
        assert_eq!(
            arrived(refused(ControlError::NoTrial)),
            Some(MoveState::There)
        );
        // It is asked again: it opens its connections at this moment, or is not there yet.
        assert_eq!(arrived(refused(ControlError::NotYet)), None);
        assert_eq!(arrived(Err::<(), _>(Unheard::Away)), None);
    }
}
