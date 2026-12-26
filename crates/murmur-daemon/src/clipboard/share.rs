//! Copying: puts something on the clipboard of all the Human's machines.

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use murmur_core::Label;
use murmur_engine::{EngineError, MAX_FILES};
use murmur_proto::{Activity, Attachment, Event};
use tokio::task::block_in_place;

use super::newest;
use crate::{
    DaemonError, files,
    house::{House, Room},
    hub::now,
};

/// The sessions to copy into so that every machine of the Human gets it, with as
/// few as possible. `current` is always one of them. A machine has another key in
/// each session, so its name has to do.
fn places(house: &House, current: &Arc<Room>) -> Vec<Arc<Room>> {
    let own = |room: &Room| {
        let names = room.hub.with(|active| {
            let engine = &active.engine;
            let machines = engine.machines().into_iter();
            let others = machines.filter(|(id, _)| *id != engine.id() && engine.is_same_human(*id));
            let names: HashSet<Label> = others.map(|(_, name)| name).collect();
            Ok::<_, DaemonError>((engine.is_foreign_session(), names))
        });
        names.unwrap_or_default()
    };
    let mut reached = own(current).1;
    let others = house.rooms().into_iter();
    let mut others: Vec<_> = others
        .filter(|room| !Arc::ptr_eq(room, current) && room.hub.has_session())
        .map(|room| (own(&room), room))
        .collect();
    // The Human's own sessions first, and those with more machines before others.
    others.sort_by_key(|((is_foreign, names), _)| (*is_foreign, usize::MAX - names.len()));
    let mut places = vec![current.clone()];
    for ((_, names), room) in others {
        if !names.is_subset(&reached) {
            reached.extend(names);
            places.push(room);
        }
    }
    places
}

/// Does it in every place. One that fails does not keep it from the others.
async fn everywhere<F: Future<Output = Result<(), DaemonError>>>(
    places: Vec<Arc<Room>>,
    share: impl Fn(Arc<Room>) -> F,
) -> Result<(), DaemonError> {
    let mut outcome = Ok(());
    for (index, room) in places.into_iter().enumerate() {
        match share(room.clone()).await {
            Ok(()) => room.hub.tell(Activity::HistoryChanged),
            Err(error) if index == 0 => outcome = Err(error),
            Err(error) => room.hub.problem(&error),
        }
    }
    outcome
}

pub(crate) async fn copy_text(
    house: &House,
    current: &Arc<Room>,
    text: String,
) -> Result<(), DaemonError> {
    let share = async |room: Arc<Room>| {
        let text = text.clone();
        room.hub
            .update(|engine| engine.copy_text(text, now()))
            .map(|_| ())
    };
    everywhere(places(house, current), share).await
}

pub(crate) async fn copy_files(
    house: &House,
    current: &Arc<Room>,
    files: Vec<PathBuf>,
) -> Result<(), DaemonError> {
    let share = async |room: Arc<Room>| {
        let files = files::import(&*room.hub.blobs()?, &files)?;
        let copied = room.hub.update(|engine| engine.copy_files(files, now()));
        copied.map(|_| ())
    };
    everywhere(places(house, current), share).await
}

/// Copies files together with those that were copied last, on whichever machine
/// that was. Returns how many there are now.
pub(crate) async fn add_files(
    house: &House,
    current: &Arc<Room>,
    new: Vec<PathBuf>,
) -> Result<usize, DaemonError> {
    let (source, before) = match newest(house)? {
        Some((room, item)) => match item.event {
            Event::ClipFiles(files) => (room, files),
            _ => (current.clone(), Vec::new()),
        },
        None => (current.clone(), Vec::new()),
    };
    if before.len() + new.len() > MAX_FILES {
        return Err(EngineError::TooManyFiles(before.len() + new.len()).into());
    }
    let count = std::sync::atomic::AtomicUsize::new(0);
    let share = async |room: Arc<Room>| {
        for file in &before {
            carry(&source, &room, file).await?;
        }
        let new = files::import(&*room.hub.blobs()?, &new)?;
        let mut all = before.clone();
        for file in new {
            // Adding the same thing twice changes nothing.
            if !all
                .iter()
                .any(|f| f.hash == file.hash && f.name == file.name)
            {
                all.push(file);
            }
        }
        count.store(all.len(), std::sync::atomic::Ordering::Relaxed);
        if all == before && Arc::ptr_eq(&room, &source) {
            return Ok(());
        }
        let copied = room.hub.update(|engine| engine.copy_files(all, now()));
        copied.map(|_| ())
    };
    everywhere(places(house, &source), share).await?;
    Ok(count.into_inner())
}

/// Makes a file of one session known in another. Each keeps its own files.
async fn carry(from: &Arc<Room>, to: &Arc<Room>, file: &Attachment) -> Result<(), DaemonError> {
    if Arc::ptr_eq(from, to) {
        return Ok(());
    }
    let there = to.hub.blobs()?;
    if there.contains(&file.hash) {
        return Ok(());
    }
    files::fetch(&from.hub, file).await?;
    let here = from.hub.blobs()?;
    block_in_place(|| here.copy_to(&there, &file.hash))?;
    Ok(())
}
