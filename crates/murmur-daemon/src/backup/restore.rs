//! Brings a backup back: first what would happen, then the thing itself.
//!
//! If a machine of the Human is left, this one logs in through it, as any new machine does.
//! Only if none is left, the rooms go on from the backup, see `murmur_engine::refound`.

use std::{collections::BTreeSet, path::Path, sync::Arc, time::Duration};

use murmur_core::Label;
use murmur_proto::{
    BackupRoom, LogLevel, LoginAsk, LoginReply, Reply, RestoreHow, RestorePreview, Restored,
    RoomFate, RoomState, RoomThere, Secret, StillThere,
};
use tokio::{
    task::block_in_place,
    time::{sleep, timeout},
};

use super::{
    auto, keeps,
    records::{Manifest, Opened},
    shelf, stage,
    write::{machine, write},
};
use crate::{
    BackupError, DaemonError,
    house::House,
    hub::now,
    login::Compared,
    own::{self, password},
};

/// Reads all of it, so that nothing of a damaged file is ever used.
fn read(house: &House, file: &Path, secret: &Secret) -> Result<Manifest, DaemonError> {
    let version = house.first().hub.fleet.version().to_owned();
    block_in_place(|| Opened::open(file, secret, &version)?.verify())
}

/// Every room of the Human's machines, as far as this one knows.
/// How long the other machines may take to say which rooms they have, after the log-in here.
const TOLD_WITHIN: Duration = Duration::from_secs(10);

/// Right after the log-in nobody told anything yet, and the rooms would look lost. A room that
/// came back beside the one of the others would be a second one, so then nothing comes back.
async fn until_told(house: &House) -> Result<(), DaemonError> {
    let told = async {
        while !own::was_told(house)? {
            sleep(Duration::from_millis(50)).await;
        }
        Ok(())
    };
    let told = timeout(TOLD_WITHIN, told).await;
    told.unwrap_or(Err(murmur_net::NetError::Unreachable.into()))
}

async fn known(house: &Arc<House>) -> Result<Vec<RoomThere>, DaemonError> {
    if house.own.group().is_none() {
        return Ok(Vec::new());
    }
    match own::handle(house, LoginAsk::Rooms, &Compared::default()).await? {
        Reply::Login(LoginReply::Rooms { rooms }) => Ok(rooms),
        _ => Err(murmur_engine::EngineError::Internal.into()),
    }
}

/// A room counts as here also if this machine was removed from it: then a backup must not
/// bring it back behind the back of those who did that.
fn fate(house: &House, others: &[RoomThere], room: &BackupRoom) -> RoomFate {
    let is_here = |one: &Arc<crate::house::Room>| one.hub.room_id() == Some(room.id);
    if house.rooms().iter().any(is_here) {
        RoomFate::Stays
    } else if !room.is_own {
        RoomFate::Invite
    } else if others.iter().any(|one| one.id == room.id) {
        RoomFate::FromOthers
    } else {
        RoomFate::Back
    }
}

/// Machines that go on with the group of the backup, and answer now.
async fn still_there(
    house: &Arc<House>,
    manifest: &Manifest,
) -> Result<Option<StillThere>, DaemonError> {
    let Some(before) = manifest.group else {
        return Ok(None);
    };
    let found = own::handle(house, LoginAsk::Find, &Compared::default()).await?;
    let Reply::Login(LoginReply::Found { humans, .. }) = found else {
        return Ok(None);
    };
    let mut humans = humans.into_iter();
    let found = humans.find(|one| keeps::is_of_line(&one.group, &before));
    Ok(found.map(|one| StillThere {
        machines: one.machines,
        address: one.address,
    }))
}

pub(super) async fn look(
    house: &Arc<House>,
    file: &Path,
    secret: &Secret,
) -> Result<RestorePreview, DaemonError> {
    let manifest = read(house, file, secret)?;
    let others = known(house).await?;
    let there = still_there(house, &manifest).await?;
    let has = manifest.has;
    let rooms: Vec<_> = has
        .rooms
        .iter()
        .map(|room| fate(house, &others, room))
        .collect();
    let back = has.rooms.iter().zip(&rooms);
    let back = back.filter(|(_, fate)| **fate == RoomFate::Back);
    let agents = back.flat_map(|(room, _)| room.agents.clone());
    let replaces = keeps::MACHINE.iter().filter(|(name, _)| {
        let path = house.folder.join(name);
        path.exists()
    });
    Ok(RestorePreview {
        bytes: std::fs::metadata(file)?.len(),
        no_folder: agents
            .filter(|agent| !Path::new(&agent.folder).is_dir())
            .collect(),
        replaces: replaces.map(|(_, words)| (*words).to_owned()).collect(),
        rooms,
        there,
        has_password: house.own.group().is_some(),
        has,
    })
}

/// The state from before gets the password of the backup that replaces it: the Human has
/// just typed that one.
fn keep_present(house: &House, secret: &Secret) -> Result<Option<std::path::PathBuf>, DaemonError> {
    let Some(name) = machine(house) else {
        return Ok(None);
    };
    let folder = shelf::usual(house);
    shelf::ready(house, &folder)?;
    let path = folder.join(shelf::name("before-restore-", &name, now()));
    let key = super::key(secret)?;
    // All of it, since this is the last moment at which it is there.
    write(house, &path, &key, true).map(|made| Some(made.file))
}

/// What checks the password of the group here, for rooms that come back into it.
fn password_here(house: &House) -> Result<Vec<(&'static str, Vec<u8>)>, DaemonError> {
    let Some(group) = house.own.group() else {
        return Ok(Vec::new());
    };
    group.with(|active| {
        let mut all = Vec::new();
        for name in keeps::PASSWORD {
            all.extend(active.engine.setting(name)?.map(|value| (name, value)));
        }
        Ok::<_, DaemonError>(all)
    })
}

pub(super) struct Wanted<'a> {
    pub(super) file: &'a Path,
    pub(super) secret: &'a Secret,
    pub(super) machine: Label,
    pub(super) how: RestoreHow,
    pub(super) password: Option<Secret>,
}

/// It counts once murmur has opened everything again.
pub(super) async fn run(
    house: &Arc<House>,
    wanted: Wanted<'_>,
    compared: &Compared,
) -> Result<Restored, DaemonError> {
    let Wanted {
        file,
        secret,
        machine,
        how,
        password,
    } = wanted;
    murmur_core::check_name(murmur_core::Named::Machine, machine.as_str())
        .map_err(murmur_engine::EngineError::from)?;
    if house.own.group().is_some() {
        let typed = password.clone().ok_or(crate::OwnError::OldNeeded)?;
        compared.note(&password::typed(house, typed).await?);
    }
    let manifest = read(house, file, secret)?;
    if let RestoreHow::Alone { lost } = &how
        && let Some(there) = still_there(house, &manifest).await?
        && !there.machines.iter().all(|name| lost.contains(name))
    {
        return Err(BackupError::StillThere(there.machines).into());
    }
    let before = block_in_place(|| keep_present(house, secret))?;
    let has = &manifest.has;
    auto::log(
        house,
        LogLevel::Info,
        format!("A backup of {} comes back", has.machine),
    );
    let mut waiting = Vec::new();
    let is_alone = matches!(how, RestoreHow::Alone { .. });
    if let RestoreHow::Through {
        through,
        password: now,
    } = how
    {
        let join = LoginAsk::Join {
            through,
            machine: machine.clone(),
            password: now.clone(),
            current: password,
        };
        match own::handle(house, join, compared).await {
            // It can have logged in there before.
            Ok(_) | Err(DaemonError::Own(crate::OwnError::AlreadyThere)) => {}
            Err(error) => return Err(error),
        }
        until_told(house).await?;
        waiting = enter(house, has.rooms.as_slice(), now, compared).await?;
    }
    let others = known(house).await?;
    let fates = has
        .rooms
        .iter()
        .map(|room| (room, fate(house, &others, room)));
    let fates: Vec<_> = fates.collect();
    let of = |wanted: RoomFate| {
        let found = fates.iter().filter(move |(_, fate)| *fate == wanted);
        found.map(|(room, _)| *room)
    };
    if is_alone {
        waiting = of(RoomFate::FromOthers)
            .map(|room| room.name.clone())
            .collect();
    }
    let plan = stage::Plan {
        folder: &house.folder,
        machine,
        version: house.first().hub.fleet.version().to_owned(),
        rooms: of(RoomFate::Back)
            .map(|room| room.id)
            .collect::<BTreeSet<_>>(),
        is_new: house.own.group().is_none(),
        password: password_here(house)?,
    };
    let version = plan.version.clone();
    let staged = block_in_place(|| stage::stage(Opened::open(file, secret, &version)?, &plan));
    let staged = staged.map_err(stopped)?;
    let still = own::info(house).machines.into_iter();
    let mut still = still.filter(|one| one.name == has.machine && !one.is_this);
    let mut rooms = staged.rooms;
    if !is_alone {
        let here = of(RoomFate::Stays).map(|room| room.name.clone());
        rooms.extend(here);
    }
    Ok(Restored {
        rooms,
        waiting,
        invite: of(RoomFate::Invite).map(|room| room.name.clone()).collect(),
        no_folder: staged.no_folder,
        before,
        still: still.next().map(|one| one.name),
    })
}

/// A full disk is the usual reason, and nothing was replaced.
fn stopped(error: DaemonError) -> DaemonError {
    match error {
        error @ DaemonError::Backup(_) => error,
        other => BackupError::Staging(other.to_string()).into(),
    }
}

/// Goes into the rooms of the backup that the other machines have. Returns those that it
/// did not get into yet.
async fn enter(
    house: &Arc<House>,
    of_backup: &[BackupRoom],
    password: Secret,
    compared: &Compared,
) -> Result<Vec<Label>, DaemonError> {
    let known = known(house).await?;
    let wanted: Vec<_> = known
        .iter()
        .filter(|room| room.is_own && room.state != RoomState::Here)
        .filter(|room| of_backup.iter().any(|one| one.id == room.id))
        .map(|room| room.id)
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let ask = LoginAsk::Enter {
        rooms: wanted.clone(),
        password,
    };
    let Reply::Login(LoginReply::Rooms { rooms }) = own::handle(house, ask, compared).await? else {
        return Ok(Vec::new());
    };
    let missing = rooms
        .into_iter()
        .filter(|room| wanted.contains(&room.id) && room.state != RoomState::Here);
    Ok(missing.map(|room| room.name).collect())
}
