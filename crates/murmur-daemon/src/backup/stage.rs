//! Puts what comes back into place. Everything is built in a folder of its own first. Only
//! when that is complete does it get a mark, and only a start of murmur with the mark moves
//! it into place. So a restore that ends anywhere before changes nothing, and one that ends
//! after it goes on at the next start.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use murmur_core::Label;
use murmur_engine::{Engine, RoomId};
use murmur_proto::BackupAgent;
use murmur_store::{Blobs, Kept, Store, StoreError};
use zeroize::Zeroizing;

use super::{
    keeps::{self, MACHINE, in_group, in_room, next_group},
    records::{BLOB, ENTRY, FILE, Opened, Parts, ROOM, RoomHead, SETTING},
    write::{private, sync},
};
use crate::{
    DaemonError,
    house::FURTHER,
    hub::now,
    own, plane,
    profile::{DATABASE, Enrolment, FILES, Profile, random},
};

const STAGE: &str = "restoring";
/// It is there once everything else is.
const READY: &str = "ready";

pub(super) struct Plan<'a> {
    pub(super) folder: &'a Path,
    pub(super) machine: Label,
    pub(super) version: String,
    /// The rooms that go on from the backup.
    pub(super) rooms: BTreeSet<[u8; 16]>,
    /// This machine has no group yet, so it gets one.
    pub(super) is_new: bool,
    /// What checks the password of the group that this machine is in.
    pub(super) password: Vec<(&'static str, Vec<u8>)>,
}

#[derive(Default)]
pub(super) struct Staged {
    pub(super) rooms: Vec<Label>,
    pub(super) no_folder: Vec<BackupAgent>,
}

/// Builds everything and marks it as ready.
pub(super) fn stage(mut from: Opened, plan: &Plan<'_>) -> Result<Staged, DaemonError> {
    let root = plan.folder.join(STAGE);
    remove(&root)?;
    let built = build(&mut from, plan, &root);
    let marked = built.and_then(|staged| {
        private(&root.join(READY))?.sync_all()?;
        sync(&root)?;
        Ok(staged)
    });
    if marked.is_err() {
        let _ = remove(&root);
    }
    marked.map_err(|error| match error {
        DaemonError::Store(error @ StoreError::Damaged(_)) => from.about(error),
        other => other,
    })
}

fn remove(root: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(root) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn build(from: &mut Opened, plan: &Plan<'_>, root: &Path) -> Result<Staged, DaemonError> {
    Profile::open(root)?;
    let files = Profile::open(&root.join("files"))?;
    let group = from.manifest.group;
    let (mut staged, mut number) = (Staged::default(), 0);
    while let Some(record) = from.take()? {
        match record.kind {
            // Only these names: what is in the file must not choose a path.
            FILE => {
                let (name, bytes) = record.named()?;
                if let Some((known, _)) = MACHINE.iter().find(|(known, _)| *known == name) {
                    files.save_bytes(known, bytes)?;
                }
            }
            ROOM => {
                let head: RoomHead = record.json()?;
                let name = format!("{:013}", now() + number);
                number += 1;
                if head.is_group && plan.is_new && group == Some(head.id) {
                    let folder = root.join(own::FOLDER).join(name);
                    begin_group(from, plan, &head, &folder)?;
                } else if !head.is_group && plan.rooms.contains(&head.id) {
                    let folder = root.join(FURTHER).join(name);
                    let gone = begin_room(from, plan, &head, &folder)?;
                    staged.no_folder.extend(gone);
                    staged.rooms.push(head.name);
                }
                // What is left of it is skipped here, since it is no record of these kinds.
            }
            _ => {}
        }
    }
    Ok(staged)
}

/// A new place with new keys. The room file is written last.
struct Place {
    profile: Profile,
    enrolment: Enrolment,
}

impl Place {
    fn new(folder: &Path, room: [u8; 16], name: Label) -> Result<Self, DaemonError> {
        let profile = Profile::open(folder)?;
        let enrolment = Enrolment {
            room,
            name,
            founder: profile.machine_key()?.id(),
            introducer: None,
            storage_key: random()?,
        };
        Ok(Self { profile, enrolment })
    }

    fn store(&self) -> Result<Store, StoreError> {
        Store::open(&self.profile.path(DATABASE), &self.enrolment.storage_key)
    }

    fn engine(&self, store: Store, version: &str) -> Result<Engine, DaemonError> {
        let room = RoomId {
            id: self.enrolment.room,
            founder: self.enrolment.founder,
        };
        let key = self.profile.machine_key()?;
        Ok(Engine::open_as(store, key, room, Some(version))?)
    }
}

/// The settings that are wanted, and the entries.
fn fill(from: &mut Opened, store: &Store, wants: fn(&str) -> bool) -> Result<(), StoreError> {
    let next = || -> Result<Option<Kept>, StoreError> {
        while let Some(record) = from.take_if(&[SETTING, ENTRY])? {
            if record.kind == ENTRY {
                return Ok(Some(Kept::Entry(record.entry()?)));
            }
            let (name, value) = record.named()?;
            if wants(name) {
                let value = Zeroizing::new(value.to_vec());
                return Ok(Some(Kept::Setting(name.to_owned(), value)));
            }
        }
        Ok(None)
    };
    let mut next = next;
    store.fill(std::iter::from_fn(|| next().transpose()))
}

fn begin_group(
    from: &mut Opened,
    plan: &Plan<'_>,
    head: &RoomHead,
    folder: &Path,
) -> Result<(), DaemonError> {
    let place = Place::new(folder, next_group(&head.id, random()?), head.name.clone())?;
    let store = place.store()?;
    fill(from, &store, in_group)?;
    let mut engine = place.engine(store, &plan.version)?;
    engine.found(plan.machine.clone(), now())?;
    plane::forget_holders(&engine)?;
    drop(engine);
    place.profile.enrol(&place.enrolment)
}

fn begin_room(
    from: &mut Opened,
    plan: &Plan<'_>,
    head: &RoomHead,
    folder: &Path,
) -> Result<Vec<BackupAgent>, DaemonError> {
    let place = Place::new(folder, head.id, head.name.clone())?;
    let store = place.store()?;
    let wants = match plan.is_new {
        true => in_room,
        // The password of now counts, and not the one of the backup.
        false => |name: &str| in_room(name) && !keeps::PASSWORD.contains(&name),
    };
    fill(from, &store, wants)?;
    for (name, value) in &plan.password {
        store.set_setting(name, value)?;
    }
    let mut engine = place.engine(store, &plan.version)?;
    let said = engine.refound(plan.machine.clone(), &head.former, now())?;
    let gone = engine.keep_agents((&head.former, said), Path::is_dir, now())?;
    drop(engine);
    blobs(from, &place)?;
    place.profile.enrol(&place.enrolment)?;
    let gone = gone.into_iter().map(|one| BackupAgent {
        name: one.agent,
        folder: one.folder,
    });
    Ok(gone.collect())
}

fn blobs(from: &mut Opened, place: &Place) -> Result<(), DaemonError> {
    let kept = Blobs::open(&place.profile.path(FILES), &place.enrolment.storage_key)?;
    while let Some(record) = from.take_if(&[BLOB])? {
        let (hash, _) = record.blob()?;
        let parts = Parts {
            from,
            part: Zeroizing::default(),
            at: 0,
        };
        let (found, _) = kept.import(parts)?;
        if found != hash {
            return Err(StoreError::Damaged("a file in the backup is another one".into()).into());
        }
    }
    Ok(())
}

/// Before murmur opens anything: brings a restore to its end that was ready, and deletes
/// one that was not. Each step can be done again. Returns whether something came back.
pub(crate) fn settle(folder: &Path) -> Result<bool, DaemonError> {
    let root = folder.join(STAGE);
    if !root.try_exists()? {
        return Ok(false);
    }
    let is_ready = root.join(READY).try_exists()?;
    if is_ready {
        for (from, to) in moves(&root, folder)? {
            if let Some(parent) = to.parent() {
                Profile::open(parent)?;
                fs::rename(&from, &to)?;
                sync(parent)?;
            }
        }
        // From here on there is nothing left to move.
        fs::remove_file(root.join(READY))?;
        sync(&root)?;
    }
    remove(&root)?;
    sync(folder)?;
    Ok(is_ready)
}

/// What is not in place yet.
fn moves(root: &Path, folder: &Path) -> std::io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut all = Vec::new();
    for (from, to) in [
        ("files", folder.to_owned()),
        (own::FOLDER, folder.join(own::FOLDER)),
        (FURTHER, folder.join(FURTHER)),
    ] {
        let from = root.join(from);
        if !from.try_exists()? {
            continue;
        }
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            all.push((entry.path(), to.join(entry.file_name())));
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARTS: [&str; 4] = [
        "files/defaults.json",
        "files/context.json",
        "own/0000000000001/room",
        "sessions/0000000000002/room",
    ];

    /// A restore that is complete, beside the data of before.
    fn staged(is_ready: bool) -> tempfile::TempDir {
        let data = tempfile::tempdir().unwrap();
        for part in PARTS {
            let path = data.path().join(STAGE).join(part);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, part).unwrap();
        }
        fs::write(data.path().join("defaults.json"), "before").unwrap();
        fs::create_dir_all(data.path().join("sessions/0000000000000")).unwrap();
        fs::write(data.path().join("sessions/0000000000000/room"), "before").unwrap();
        if is_ready {
            fs::write(data.path().join(STAGE).join(READY), "").unwrap();
        }
        data
    }

    fn place(data: &Path, part: &str) -> PathBuf {
        data.join(part.strip_prefix("files/").unwrap_or(part))
    }

    fn is_back(data: &Path) {
        for part in PARTS {
            let found = fs::read_to_string(place(data, part)).unwrap();
            assert_eq!(found, part);
        }
        let other = fs::read_to_string(data.join("sessions/0000000000000/room"));
        assert_eq!(other.unwrap(), "before");
        assert!(!data.join(STAGE).exists());
    }

    #[test]
    fn what_was_not_ready_changes_nothing() {
        let data = staged(false);
        assert!(!settle(data.path()).unwrap());
        let found = fs::read_to_string(data.path().join("defaults.json"));
        assert_eq!(found.unwrap(), "before");
        assert!(!data.path().join("own").exists() && !data.path().join(STAGE).exists());
        // Nothing is left to do.
        assert!(!settle(data.path()).unwrap());
    }

    /// The computer stops after each of the moves, and murmur starts again.
    #[test]
    fn a_crash_at_any_move_is_finished_by_the_next_start() {
        let moved = moves(&staged(true).path().join(STAGE), Path::new("x"));
        let count = moved.unwrap().len();
        assert_eq!(count, PARTS.len());
        for done in 0..=count {
            let data = staged(true);
            let root = data.path().join(STAGE);
            for (from, to) in moves(&root, data.path()).unwrap().into_iter().take(done) {
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::rename(from, to).unwrap();
            }
            assert!(settle(data.path()).unwrap(), "after {done}");
            is_back(data.path());
        }
    }

    /// It stops between the last move and the end of the cleaning up.
    #[test]
    fn a_crash_while_it_cleans_up_brings_nothing_back_twice() {
        let data = staged(true);
        assert!(settle(data.path()).unwrap());
        fs::write(data.path().join("defaults.json"), "changed since then").unwrap();
        fs::create_dir_all(data.path().join(STAGE).join("files")).unwrap();
        assert!(!settle(data.path()).unwrap());
        let found = fs::read_to_string(data.path().join("defaults.json"));
        assert_eq!(found.unwrap(), "changed since then");
    }
}
