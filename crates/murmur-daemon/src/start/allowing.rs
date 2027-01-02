//! The Human's yes for starting agents on a machine, and its end.

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_proto::{Area, PinMark, Reply, StartAsk, StartFolders, StartReply};

use super::{note_folders, places, told};
use crate::{
    DaemonError, RoleError, StartError,
    house::House,
    hub::Hub,
    human::{self, Shown},
};

/// By a client, for any machine. The PIN comes with a yes, and this machine looks at it
/// in any case.
pub(super) async fn allow_by(
    house: &House,
    hub: &Hub,
    (machine, name): (MachineId, &Label),
    ask: StartAsk,
) -> Result<Reply, DaemonError> {
    let StartAsk::Allow {
        allowed,
        folders,
        pin,
        before,
        password,
        ..
    } = ask
    else {
        return Err(EngineError::Internal.into());
    };
    let is_here = machine == hub.key.id();
    let shown = Shown::Typed(pin.clone());
    let away = StartError::Away(name.clone());
    match (allowed, is_here) {
        (true, true) => allow(house, hub, shown, None, folders).await?,
        (false, true) => forbid(house)?,
        (true, false) => {
            human::decides(hub, Area::Starts, &shown).await?;
            let typed = (pin, before, password);
            let done = human::allow_there(hub, machine, Area::Starts, typed, (None, folders));
            done.await.map_err(|error| error.or_away(away))?;
        }
        (false, false) => {
            let done = human::forbid_there(hub, machine, Area::Starts).await;
            done.map_err(|error| error.or_away(away))?;
        }
    }
    Ok(Reply::Start(StartReply::Done))
}

/// The yes for this machine. `given` is as in `human::allow`.
pub(crate) async fn allow(
    house: &House,
    hub: &Hub,
    shown: Shown<'_>,
    given: Option<PinMark>,
    folders: Option<StartFolders>,
) -> Result<(), DaemonError> {
    if house.starter.is_none() {
        return Err(RoleError::StartUnsupported.into());
    }
    // Of a yes that ended without a word, as when this machine was removed.
    places::forget(house)?;
    let was_open = places::is_open(house);
    human::allow(house, hub, Area::Starts, shown, given).await?;
    if let Some(folders) = folders
        && let Err(error) = places::choose(house, &folders)
    {
        // The Human meant the yes for these folders only.
        if !was_open {
            forbid(house)?;
        }
        return Err(error);
    }
    told::keep(house)?;
    look_again(house);
    Ok(())
}

pub(crate) fn forbid(house: &House) -> Result<(), DaemonError> {
    human::forbid(house, Area::Starts)?;
    places::forget(house)?;
    told::keep(house)?;
    look_again(house);
    Ok(())
}

fn look_again(house: &House) {
    for room in house.rooms() {
        note_folders(house, &room.hub);
        room.hub.changed();
    }
}
