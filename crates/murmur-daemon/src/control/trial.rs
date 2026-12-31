//! Another network, on trial. It could end the way to this machine, and then nobody who
//! is away could bring it back. So it goes back by itself, unless the machine that asked
//! reaches it again and says so.

use std::{sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_proto::{ControlReply, NetChange, TRY_SECONDS};
use serde::{Deserialize, Serialize};
use tokio::time::sleep;

use crate::{
    ControlError, DaemonError,
    house::{House, Room, hex},
    hub::{Hub, now},
    human, nets,
    profile::{TRIAL, random},
    requests::After,
};

/// Kept in a file, so that a restart cannot leave the machine out of reach.
#[derive(Clone, Serialize, Deserialize)]
struct Trial {
    id: String,
    /// `None` for a client of this machine, such as its page.
    asker: Option<MachineId>,
    net: Label,
    /// The profile of the network client to go back to.
    back: String,
    /// In Unix milliseconds.
    until: u64,
    /// The machine is on the other network.
    is_there: bool,
}

fn load(house: &House) -> Result<Option<Trial>, DaemonError> {
    house
        .profile()?
        .load::<Option<Trial>>(TRIAL)
        .map(Option::flatten)
}

fn save(house: &House, trial: Option<&Trial>) -> Result<(), DaemonError> {
    house.profile()?.save(TRIAL, &trial)
}

/// Only prepares it. `switch` follows once the answer is on its way.
pub(super) async fn begin(
    house: &House,
    hub: &Hub,
    change: &NetChange,
    asker: Option<MachineId>,
) -> Result<(ControlReply, After), DaemonError> {
    let NetChange::Use { net } = change else {
        return Err(ControlError::NotOffered.into());
    };
    let _alone = lock_trial(house)?;
    if load(house)?.is_some() {
        return Err(ControlError::Busy.into());
    }
    let back = nets::can_use(hub, net).await?;
    let trial = Trial {
        id: hex(&random::<16>()?),
        asker,
        net: net.clone(),
        back,
        until: now() + TRY_SECONDS * 1000,
        is_there: false,
    };
    save(house, Some(&trial))?;
    let text = format!(
        "The machine tries the net {net} for {} minutes. It stays there if it can be reached \
         from here again.",
        TRY_SECONDS / 60
    );
    let reply = ControlReply::Trying {
        id: trial.id,
        seconds: TRY_SECONDS,
        text,
    };
    Ok((reply, After::Try(net.clone())))
}

fn lock_trial(house: &House) -> Result<tokio::sync::MutexGuard<'_, ()>, DaemonError> {
    house
        .trying
        .try_lock()
        .map_err(|_| ControlError::Busy.into())
}

pub(crate) async fn switch(house: Arc<House>, room: Arc<Room>, net: Label) {
    let switched = nets::switch(&room.hub, &net).await;
    let result = match (switched, load(&house)) {
        (Ok(true), Ok(Some(trial))) => {
            let is_there = true;
            save(&house, Some(&Trial { is_there, ..trial }))
        }
        (Ok(true), _) => Ok(()),
        // It was there already, or came back.
        (Ok(false), _) => save(&house, None),
        (Err(error), _) => {
            room.hub.problem(&error);
            let _ = save(&house, None);
            return;
        }
    };
    if let Err(error) = result {
        room.hub.problem(&error);
    }
    house.reopen.notify_one();
}

/// The Human's machine came through on the new way.
pub(super) fn keep(house: &House, id: &str, asker: Option<MachineId>) -> Result<(), DaemonError> {
    let trial = load(house)?.filter(|trial| trial.id == id && trial.asker == asker);
    match trial.ok_or(ControlError::NoTrial)? {
        Trial { is_there: true, .. } => save(house, None),
        _ => Err(ControlError::NotYet.into()),
    }
}

/// Goes back in time, also after a restart.
pub(crate) async fn run(house: Arc<House>) {
    loop {
        let Ok(Some(trial)) = load(&house) else {
            // One that begins ends in opening everything again, with a new task here.
            return;
        };
        // A clock that was set back must not keep it there.
        let left = trial.until.saturating_sub(now()).min(TRY_SECONDS * 1000);
        if left > 0 {
            sleep(Duration::from_millis(left)).await;
            continue;
        }
        let hub = house.usual().hub.clone();
        // Somebody may have kept it since, and the file says so.
        let is_open = |found: Result<Option<Trial>, _>| matches!(found, Ok(Some(found)) if found.id == trial.id);
        if !is_open(load(&house)) {
            return;
        }
        let went = nets::go_back(&hub, &trial.back).await;
        let _ = save(&house, None);
        match went {
            Ok(()) => {
                let (this, net) = (human::own_name(&hub), trial.net.to_string());
                hub.problem(&ControlError::WentBack(this, net).into());
            }
            Err(error) => hub.problem(&error),
        }
        house.reopen.notify_one();
        return;
    }
}
