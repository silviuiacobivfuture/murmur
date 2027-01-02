//! The newest automatic backup also goes to the other machines of the Human. They cannot
//! open it: it is encrypted with the password of the backups.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use murmur_core::{Label, MachineId};
use murmur_proto::{
    BACKUP_PART, BackupPiece, LogLevel, PeerAnswer, PeerAsked, PeerOwn, PeerOwnAnswer,
};
use murmur_store::{Space, StoreError, spare};
use tokio::task::block_in_place;

use super::{auto, shelf, write::sync};
use crate::{
    BackupError, DaemonError,
    house::House,
    hub::{Hub, lock, now},
    human,
    profile::Profile,
    shared::MAX_AHEAD,
};

/// The other machines of the Human.
pub(super) fn others(house: &House) -> Vec<(MachineId, Label)> {
    let Some(group) = house.own.group() else {
        return Vec::new();
    };
    let all = group.with(|active| Ok::<_, DaemonError>(active.engine.machines()));
    let mut all = all.unwrap_or_default();
    all.retain(|(id, _)| *id != group.key.id());
    all
}

/// Gives it to each machine that is there and does not have it.
pub(super) async fn send(house: &House) -> Result<(), DaemonError> {
    let book = auto::load(house)?;
    let (Some(group), Some(at), Some(path)) = (house.own.group(), book.last, book.file) else {
        return Ok(());
    };
    if !book.auto.copies {
        return Ok(());
    }
    let online: Vec<_> = lock(&group.links).keys().copied().collect();
    let wanted = others(house)
        .into_iter()
        .filter(|(machine, _)| online.contains(machine) && !book.copied.contains(&(*machine, at)));
    let wanted: Vec<_> = wanted.collect();
    if wanted.is_empty() || !path.try_exists().unwrap_or(false) {
        return Ok(());
    }
    let (hash, bytes) = block_in_place(|| hash_of(&path))?;
    for (machine, name) in wanted {
        match give(&group, machine, &path, (at, bytes, hash)).await {
            Ok(true) => {
                auto::log(
                    house,
                    LogLevel::Info,
                    format!("{name} has the newest backup"),
                );
                auto::change(house, |book| {
                    book.copied.retain(|(other, _)| *other != machine);
                    book.copied.push((machine, at));
                })?;
            }
            // It goes on when that machine is there again.
            Ok(false) => {}
            Err(error) => house.first().hub.problem(&error.about(Some(name))),
        }
    }
    Ok(())
}

fn hash_of(path: &Path) -> std::io::Result<([u8; 32], u64)> {
    let mut hasher = blake3::Hasher::new();
    let bytes = std::io::copy(&mut File::open(path)?, &mut hasher)?;
    Ok((*hasher.finalize().as_bytes(), bytes))
}

async fn give(
    group: &Hub,
    machine: MachineId,
    path: &Path,
    (at, bytes, hash): (u64, u64, [u8; 32]),
) -> Result<bool, DaemonError> {
    let piece = |from, piece| BackupPiece {
        at,
        bytes,
        hash,
        from,
        piece,
    };
    let Some(mut has) = ask(group, machine, piece(0, String::new())).await? else {
        return Ok(false);
    };
    while has < bytes {
        let part = block_in_place(|| part(path, has))?;
        let Some(now) = ask(group, machine, piece(has, STANDARD.encode(part))).await? else {
            return Ok(false);
        };
        // It did not take it. Trying for ever would not help.
        if now <= has {
            return Ok(false);
        }
        has = now;
    }
    Ok(has == bytes)
}

fn part(path: &Path, from: u64) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut part = Vec::with_capacity(BACKUP_PART);
    file.take(BACKUP_PART as u64).read_to_end(&mut part)?;
    Ok(part)
}

/// `None` if it is away.
async fn ask(
    group: &Hub,
    machine: MachineId,
    piece: BackupPiece,
) -> Result<Option<u64>, DaemonError> {
    let asked = PeerAsked::Own(PeerOwn::Backup(piece));
    match human::ask(group, machine, &asked, None).await {
        Ok(PeerAnswer::Own(PeerOwnAnswer::Kept(has))) => Ok(Some(has)),
        Ok(_) | Err(human::Unheard::Away) => Ok(None),
        Err(human::Unheard::Other(error)) => Err(error),
    }
}

/// Another machine of the Human wants this one to keep a piece. Returns how much of that
/// backup is here now.
pub(crate) fn keep(
    house: &House,
    group: &Hub,
    machine: MachineId,
    piece: &BackupPiece,
) -> Result<u64, DaemonError> {
    let folder = shelf::of_other(house, machine);
    let name = group.machine_name(machine).ok_or(DaemonError::NoRoom)?;
    let _alone = lock(&house.own.backup.taking);
    block_in_place(|| take(&folder, &name, piece, now()))
}

fn take(folder: &Path, name: &Label, piece: &BackupPiece, now: u64) -> Result<u64, DaemonError> {
    if piece.at > now.saturating_add(MAX_AHEAD) {
        return Err(DaemonError::Clock(Some(name.clone())));
    }
    Profile::open(folder)?;
    let whole = folder.join(shelf::automatic(name, piece.at));
    if let Ok(found) = fs::metadata(&whole) {
        return Ok(found.len());
    }
    // There is only one that is not complete, and it says of which backup it is.
    let mark = blake3::hash(&[piece.hash.as_slice(), &piece.at.to_le_bytes()].concat());
    let part = folder.join(format!("{}.part", &mark.to_hex()[..16]));
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ending| ending == "part") && path != part {
            fs::remove_file(path)?;
        }
    }
    let has = fs::metadata(&part).map_or(0, |found| found.len());
    if piece.piece.is_empty() || piece.from != has {
        return Ok(has);
    }
    let bytes = STANDARD.decode(&piece.piece);
    let bytes = bytes.map_err(|_| StoreError::Damaged("a piece of a backup".into()))?;
    let after = has + bytes.len() as u64;
    if after > piece.bytes || bytes.len() > BACKUP_PART {
        return Ok(has);
    }
    let space = Space::of(folder)?;
    if space.free < (piece.bytes - has).saturating_add(spare(space)) {
        return Err(BackupError::NoPlace.into());
    }
    let mut options = OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&part)?;
    file.write_all(&bytes)?;
    if after < piece.bytes {
        return Ok(after);
    }
    file.sync_all()?;
    drop(file);
    if hash_of(&part)?.0 != piece.hash {
        fs::remove_file(&part)?;
        return Ok(0);
    }
    fs::rename(&part, &whole)?;
    sync(folder)?;
    shelf::tidy(folder, None, now)?;
    Ok(after)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const NOW: u64 = 1_798_761_600_000;

    fn piece(all: &[u8], from: usize, to: usize) -> BackupPiece {
        BackupPiece {
            at: NOW,
            bytes: all.len() as u64,
            hash: *blake3::hash(all).as_bytes(),
            from: from as u64,
            piece: STANDARD.encode(&all[from..to]),
        }
    }

    fn names(folder: &Path) -> Vec<String> {
        let all = fs::read_dir(folder).unwrap();
        all.map(|one| one.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    #[test]
    fn pieces_become_the_same_file_also_after_a_break() {
        let folder = tempfile::tempdir().unwrap();
        let desk: Label = "desk".parse().unwrap();
        let all: Vec<u8> = (0..100).collect();
        let take = |piece: &BackupPiece| take(folder.path(), &desk, piece, NOW).unwrap();
        assert_eq!(take(&piece(&all, 0, 0)), 0);
        assert_eq!(take(&piece(&all, 0, 60)), 60);
        // The same one again, and one from too far on.
        assert_eq!(take(&piece(&all, 0, 60)), 60);
        assert_eq!(take(&piece(&all, 70, 80)), 60);
        assert_eq!(take(&piece(&all, 60, 100)), 100);
        let name = shelf::automatic(&desk, NOW);
        assert_eq!(names(folder.path()), std::slice::from_ref(&name));
        assert_eq!(fs::read(folder.path().join(name)).unwrap(), all);
        assert_eq!(take(&piece(&all, 0, 0)), 100);
    }

    #[test]
    fn what_is_not_the_backup_that_was_said_is_not_kept() {
        let folder = tempfile::tempdir().unwrap();
        let desk: Label = "desk".parse().unwrap();
        let all = [1; 50];
        let mut wrong = piece(&all, 0, 50);
        wrong.hash = [0; 32];
        assert_eq!(take(folder.path(), &desk, &wrong, NOW).unwrap(), 0);
        let mut more = piece(&all, 0, 50);
        more.bytes = 10;
        assert_eq!(take(folder.path(), &desk, &more, NOW).unwrap(), 0);
        let mut late = piece(&all, 0, 50);
        late.at = NOW + 2 * MAX_AHEAD;
        assert!(take(folder.path(), &desk, &late, NOW).is_err());
        assert!(names(folder.path()).is_empty());
        // Another one begins: what is left of the first goes.
        take(folder.path(), &desk, &piece(&all, 0, 20), NOW).unwrap();
        let other = [2; 50];
        take(folder.path(), &desk, &piece(&other, 0, 20), NOW).unwrap();
        assert_eq!(names(folder.path()).len(), 1);
    }
}
