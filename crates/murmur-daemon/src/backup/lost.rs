//! A machine that was stolen, or that nobody has any more: it goes out of everything in one
//! step. `own` does that, for each room and the group. Here is what the Human should know
//! before and after.

use murmur_core::Label;
use murmur_proto::{
    BackupReply, LogLevel, LoginAsk, LoginReply, LostPreview, Reply, RoomThere, Secret,
};

use super::{auto, shelf};
use crate::{BackupError, DaemonError, OwnError, house::House, login::Compared, own, page, plane};

/// A machine of the Human that is not this one.
fn known(house: &House, machine: &Label) -> Result<bool, DaemonError> {
    if house.own.group().is_none() {
        return Err(OwnError::NoPassword.into());
    }
    let all = own::info(house).machines;
    let found = all.into_iter().find(|one| one.name == *machine);
    let found = found.ok_or_else(|| BackupError::UnknownMachine(machine.clone()))?;
    match found.is_this {
        true => Err(BackupError::ThisMachine.into()),
        false => Ok(found.online),
    }
}

pub(super) async fn look(house: &House, machine: Label) -> Result<LostPreview, DaemonError> {
    let online = known(house, &machine)?;
    let house = house.shared()?;
    let rooms = own::handle(&house, LoginAsk::Rooms, &Compared::default()).await?;
    let Reply::Login(LoginReply::Rooms { rooms }) = rooms else {
        return Err(murmur_engine::EngineError::Internal.into());
    };
    let its = |room: &&RoomThere| room.machines.contains(&machine);
    let is_only = |room: &&RoomThere| room.is_own && room.machines == [machine.clone()];
    let name = |room: &RoomThere| room.name.clone();
    let group = house.own.group();
    let named = page::holder(&house).zip(group.as_deref());
    let serves_page = named.and_then(|(id, group)| group.machine_name(id)) == Some(machine.clone());
    let mut leads = Vec::new();
    for room in house.rooms() {
        let Some((_, name)) = room.hub.room() else {
            continue;
        };
        let (lead, machines) = room.hub.with(|active| {
            let engine = &active.engine;
            Ok::<_, DaemonError>((engine.lead(), engine.machines()))
        })?;
        // In a room it can have another name than in the group.
        let is_it = |id| {
            let known = own::in_group(&house, id);
            let named = known.zip(house.own.group());
            named.and_then(|(id, group)| group.machine_name(id)) == Some(machine.clone())
        };
        let key = machines.into_iter().find(|(id, _)| is_it(*id));
        let Some((_, here)) = key else { continue };
        if let Some(lead) = lead.filter(|lead| lead.machine == here) {
            leads.push(format!("{} in {name}", lead.agent));
        }
    }
    let folder = auto::load(&house)?.folder(&house);
    let mut backups = shelf::list(&house, &folder, group.as_deref());
    backups.retain(|file| file.of.as_ref() == Some(&machine));
    Ok(LostPreview {
        online,
        rooms: rooms.iter().filter(its).map(name).collect(),
        only_there: rooms.iter().filter(is_only).map(name).collect(),
        leads,
        serves_page,
        plane: plane::only_on(&house, &machine),
        backups,
        machine,
    })
}

pub(super) async fn remove(
    house: &House,
    machine: Label,
    password: Secret,
    compared: &Compared,
) -> Result<BackupReply, DaemonError> {
    known(house, &machine)?;
    let house = house.shared()?;
    let ask = LoginAsk::Remove {
        machine: machine.clone(),
        password,
    };
    let Reply::Login(LoginReply::Removed { missed }) = own::handle(&house, ask, compared).await?
    else {
        return Err(murmur_engine::EngineError::Internal.into());
    };
    let text = format!("The Human said that {machine} is lost. It is out of every room");
    auto::log(&house, LogLevel::Warning, text);
    Ok(BackupReply::Removed { missed })
}
