//! Makes one file with everything that this machine knows.

use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
};

use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{BackupAgent, BackupHas, BackupMade, BackupRoom};
use murmur_store::{Blobs, Kept, Seed, Snapshot, StoreError};
use zeroize::Zeroizing;

use super::{
    keeps::MACHINE,
    records::{BLOB, FILE, MANIFEST, Manifest, PART, ROOM, RoomHead, SETTING, Writer, about},
};
use crate::{
    BackupError, DaemonError,
    house::House,
    hub::{Hub, now},
    own, plane,
};

pub(super) struct Key {
    pub(super) seed: Seed,
    pub(super) key: Zeroizing<[u8; 32]>,
}

/// One room as it is at one moment.
struct Gathered {
    head: RoomHead,
    shown: BackupRoom,
    snapshot: Snapshot,
    blobs: Option<Arc<Blobs>>,
}

fn gather(hub: &Hub, is_group: bool) -> Result<Gathered, DaemonError> {
    let (id, name) = hub.room().ok_or(DaemonError::NoRoom)?;
    let (former, snapshot, agents, is_own) = hub.with(|active| {
        let engine: &Engine = &active.engine;
        let (former, snapshot) = engine.for_backup()?;
        let agents = engine.agents().into_iter().map(|agent| BackupAgent {
            name: agent.name,
            folder: agent.folder,
        });
        Ok::<_, EngineError>((
            former,
            snapshot,
            agents.collect::<Vec<_>>(),
            !engine.is_foreign_room(),
        ))
    })?;
    let (mut entries, mut newest) = (0, 0);
    snapshot.read(|kept| {
        if let Kept::Entry(stored) = kept {
            entries += 1;
            newest = newest.max(stored.entry.timestamp.millis);
        }
        Ok::<_, StoreError>(())
    })?;
    Ok(Gathered {
        shown: BackupRoom {
            id,
            name: name.clone(),
            is_own,
            entries,
            newest,
            agents,
        },
        head: RoomHead {
            id,
            name,
            is_group,
            former,
        },
        snapshot,
        blobs: hub.blobs().ok(),
    })
}

fn is_used(hub: &Hub) -> bool {
    let is_whole = |hub: &Hub| {
        let is_member =
            hub.with(|active| Ok::<_, EngineError>(active.engine.is_member(active.engine.id())));
        is_member.unwrap_or(false)
    };
    hub.is_in_room()
        && !hub.is_removed()
        && !hub.is_leaving.load(Ordering::Relaxed)
        && is_whole(hub)
}

/// What a file name can have.
pub(super) fn machine(house: &House) -> Option<Label> {
    let places = house.own.group().into_iter();
    let rooms = house.rooms().into_iter().map(|room| room.hub.clone());
    let mut all = places.chain(rooms);
    all.find_map(|hub| hub.machine_name(hub.key.id()))
}

/// Writes it. Until all of it is on the disk, it has another name.
pub(super) fn write(
    house: &House,
    path: &Path,
    key: &Key,
    with_files: bool,
) -> Result<BackupMade, DaemonError> {
    let folder = path.parent().filter(|folder| folder.is_dir());
    let Some(folder) = folder.filter(|_| path.is_absolute()) else {
        return Err(BackupError::Folder(path.to_owned()).into());
    };
    if path.try_exists().unwrap_or(true) {
        return Err(BackupError::Exists(path.to_owned()).into());
    }
    let mut rooms = Vec::new();
    for room in house.rooms() {
        if is_used(&room.hub) {
            rooms.push(gather(&room.hub, false)?);
        }
    }
    let group = house.own.group().filter(|group| is_used(group));
    let group = group.map(|group| gather(&group, true)).transpose()?;
    let machine = machine(house).filter(|_| !rooms.is_empty() || group.is_some());
    let machine = machine.ok_or(BackupError::NothingThere)?;
    let manifest = Manifest {
        group: group.as_ref().map(|group| group.head.id),
        has: BackupHas {
            at: now(),
            machine,
            version: house.first().hub.fleet.version().to_owned(),
            system: std::env::consts::OS.into(),
            machines: own::info(house)
                .machines
                .into_iter()
                .map(|one| one.name)
                .collect(),
            plane: plane::accounts_here(house),
            files: with_files
                .then(|| files(&rooms).map(|all| all.len() as u32))
                .transpose()?,
            rooms: rooms.iter().map(|room| room.shown.clone()).collect(),
        },
    };
    let unfinished = unfinished(path);
    let written = private(&unfinished)
        .map_err(StoreError::from)
        .and_then(|file| {
            let mut writer = Writer::begin(file, &key.seed, &key.key)?;
            writer.json(MANIFEST, &manifest)?;
            for (name, _) in MACHINE {
                match fs::read(house.folder.join(name)) {
                    Ok(bytes) => writer.named(FILE, name, &Zeroizing::new(bytes))?,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.into()),
                }
            }
            for room in group
                .iter()
                .chain(rooms.iter().filter(|room| room.shown.is_own))
            {
                put(&mut writer, room, with_files && !room.head.is_group)?;
            }
            writer.finish()?;
            fs::rename(&unfinished, path)?;
            sync(folder)?;
            Ok(fs::metadata(path)?.len())
        });
    match written {
        Ok(bytes) => Ok(BackupMade {
            file: path.to_owned(),
            bytes,
            has: manifest.has,
        }),
        Err(error) => {
            let _ = fs::remove_file(&unfinished);
            Err(match error {
                StoreError::Io(detail) => BackupError::Write(path.to_owned(), detail).into(),
                StoreError::DiskFull => BackupError::DiskFull(path.to_owned()).into(),
                other => about(path, other),
            })
        }
    }
}

/// Of the rooms that come back from a backup.
fn files(rooms: &[Gathered]) -> Result<BTreeSet<murmur_store::Hash>, StoreError> {
    let mut all = BTreeSet::new();
    for room in rooms.iter().filter(|room| room.shown.is_own) {
        if let Some(blobs) = &room.blobs {
            all.extend(blobs.all()?);
        }
    }
    Ok(all)
}

fn put(writer: &mut Writer, room: &Gathered, with_files: bool) -> Result<(), StoreError> {
    writer.json(ROOM, &room.head)?;
    room.snapshot.read(|kept| match kept {
        Kept::Setting(name, value) => writer.named(SETTING, &name, &value),
        // The log of the group says only who was in it, and a new group begins anew.
        Kept::Entry(_) if room.head.is_group => Ok(()),
        Kept::Entry(stored) => writer.entry(&stored),
    })?;
    let blobs = room.blobs.as_ref().filter(|_| with_files);
    let Some(blobs) = blobs else { return Ok(()) };
    for hash in blobs.all()? {
        // It can be deleted meanwhile.
        let Ok(mut reader) = blobs.read(&hash) else {
            continue;
        };
        writer.put(BLOB, &[&hash, &blobs.stored_size(&hash).to_le_bytes()])?;
        while let Some(part) = reader.next_chunk()? {
            writer.put(PART, &[&part])?;
        }
    }
    Ok(())
}

/// What it is called until it is complete.
pub(super) fn unfinished(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    path.with_file_name(name)
}

/// Makes a rename durable. Windows does that by itself.
pub(super) fn sync(folder: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

/// A file that only this account can read.
pub(super) fn private(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}
