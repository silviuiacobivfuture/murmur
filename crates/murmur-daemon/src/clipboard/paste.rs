//! Pasting files. They can be large, so a paste is written down until it ends:
//! after a lost connection, a restart or a power cut the Human is asked whether
//! it should continue. What has arrived is kept, and checked at the end.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use murmur_net::NetError;
use murmur_proto::{
    Activity, Attachment, EntryId, Event, Item, PasteInfo, PasteState, Pasted, Reply,
};
use serde::{Deserialize, Serialize};
use tokio::{sync::Notify, task::block_in_place};

use super::{ClipboardError, collect, newest, pasted};
use crate::{
    DaemonError, files,
    house::{House, Room},
    hub::{Active, lock, now},
    profile::Profile,
    versions,
};

const RECORD: &str = "paste.json";
const FOLDER: &str = "pasted";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    #[serde(rename = "session")]
    room: [u8; 16],
    entry: EntryId,
    started: u64,
}

pub(crate) struct Pastes {
    /// The machine's folder, whichever room a paste is from.
    profile: Profile,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    record: Option<Record>,
    /// Ends the paste that is going on, if one is.
    running: Option<Arc<Notify>>,
}

impl Pastes {
    pub(crate) fn open(profile: Profile) -> Self {
        // A damaged record is worth nothing, so it is as good as none.
        let record = profile.load(RECORD).ok().flatten();
        Self {
            profile,
            state: Mutex::new(State {
                record,
                running: None,
            }),
        }
    }

    /// Takes the place of any other paste.
    fn begin(&self, record: Record) -> Result<Attempt<'_>, DaemonError> {
        let mut state = lock(&self.state);
        if let Some(running) = &state.running {
            if state.record.as_ref().map(|r| r.entry) == Some(record.entry) {
                return Err(ClipboardError::AlreadyPasting.into());
            }
            running.notify_one();
        }
        block_in_place(|| self.profile.save(RECORD, &record))?;
        let stop = Arc::new(Notify::new());
        state.running = Some(stop.clone());
        state.record = Some(record);
        Ok(Attempt { pastes: self, stop })
    }

    fn record(&self) -> Option<Record> {
        lock(&self.state).record.clone()
    }

    fn forget(&self) -> Result<(), DaemonError> {
        let mut state = lock(&self.state);
        if let Some(running) = state.running.take() {
            running.notify_one();
        }
        state.record = None;
        block_in_place(|| self.profile.delete(RECORD))
    }
}

/// A paste that is going on, until dropped.
struct Attempt<'a> {
    pastes: &'a Pastes,
    stop: Arc<Notify>,
}

impl Attempt<'_> {
    fn is_current(&self, state: &State) -> bool {
        let running = state.running.as_ref();
        running.is_some_and(|running| Arc::ptr_eq(running, &self.stop))
    }

    /// Nothing is left to continue.
    fn end(&self) -> Result<(), DaemonError> {
        let is_current = self.is_current(&lock(&self.pastes.state));
        if is_current {
            self.pastes.forget()?;
        }
        Ok(())
    }
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.pastes.state);
        if self.is_current(&state) {
            state.running = None;
        }
    }
}

fn room_of(house: &House, record: &Record) -> Option<Arc<Room>> {
    let mut rooms = house.rooms().into_iter();
    rooms.find(|room| room.hub.room_id() == Some(record.room))
}

/// The interrupted paste, unless its clip or its room is gone.
fn find(house: &House, record: &Record) -> Option<(Arc<Room>, Item, Vec<Attachment>)> {
    let room = room_of(house, record)?;
    let entry = room.hub.with(|active| active.engine.entry(record.entry));
    let item = entry.ok()??;
    let Event::ClipFiles(files) = &item.event else {
        return None;
    };
    let files = files.clone();
    Some((room, item, files))
}

/// Whether the machine where it was copied is connected.
fn is_near(room: &Room, item: &Item) -> bool {
    item.id.author == room.hub.key.id() || lock(&room.hub.links).contains_key(&item.id.author)
}

/// For display. `None` if no paste is going on or was interrupted.
pub(crate) fn info(house: &House) -> Option<PasteInfo> {
    let record = house.pastes.record()?;
    let (room, item, files) = find(house, &record)?;
    let blobs = room.hub.blobs().ok()?;
    let is_running = lock(&house.pastes.state).running.is_some();
    let arrived = files.iter().map(|f| blobs.arrived(&f.hash, f.size));
    let (done, total) = (arrived.sum(), files.iter().map(|f| f.size).sum());
    let name = |file: &Attachment| match file.is_folder() {
        true => format!("{}/", file.name),
        false => file.name.clone(),
    };
    let newest = newest(house).ok().flatten();
    Some(PasteInfo {
        names: files.iter().map(name).collect(),
        done,
        total,
        started: record.started,
        state: match is_running {
            true => PasteState::Running,
            false if done == total || is_near(&room, &item) => PasteState::Ready,
            false => PasteState::Waiting,
        },
        is_old: newest.is_some_and(|(_, newest)| newest.id != record.entry),
        from: item.machine,
    })
}

/// With where and when it was copied, so that nobody pastes something old unnoticed.
fn answer(room: &Room, item: &Item, content: Pasted, texts: usize) -> Reply {
    let is_own = item.id.author == room.hub.key.id();
    Reply::Pasted {
        content,
        from: (!is_own).then(|| item.machine.clone()),
        at: Some(item.timestamp.millis),
        texts,
    }
}

/// Fetches the newest clip, or continues the paste that was interrupted.
pub(crate) async fn paste(house: &House, resume: bool) -> Result<Reply, DaemonError> {
    let (room, item, files) = if resume {
        let record = house.pastes.record();
        let record = record.ok_or(ClipboardError::NothingToContinue)?;
        let Some(found) = find(house, &record) else {
            house.pastes.forget()?;
            return Err(ClipboardError::NothingToContinue.into());
        };
        found
    } else {
        let newest = newest(house)?;
        // Else the Human would paste something old without noticing.
        let known = newest.as_ref().map(|(_, item)| item.timestamp);
        for room in house.rooms().into_iter().filter(|r| r.hub.is_in_room()) {
            let held = |active: &mut Active| Ok::<_, DaemonError>(active.engine.held_clip());
            if let Some((at, machine)) = room.hub.with(held)?
                && known.is_none_or(|known| known < at)
            {
                versions::require_same(&room.hub, machine)?;
            }
        }
        let (room, item) = newest.ok_or(ClipboardError::NothingShared)?;
        let files = match &item.event {
            Event::ClipText(text) => {
                return Ok(answer(&room, &item, Pasted::Text(text.clone()), 0));
            }
            Event::ClipFiles(files) if !files.is_empty() => files.clone(),
            _ => return Err(ClipboardError::NothingShared.into()),
        };
        (room, item, files)
    };
    let record = Record {
        room: room.hub.room_id().ok_or(DaemonError::NoRoom)?,
        entry: item.id,
        started: now(),
    };
    let attempt = house.pastes.begin(record)?;
    house.tell_all(&Activity::StatusChanged);
    let gathered = tokio::select! {
        gathered = gather(house, &room, &files) => gathered,
        () = attempt.stop.notified() => Err(ClipboardError::Replaced.into()),
    };
    let result = match gathered {
        Ok((texts, files)) => {
            let text = collect::joined(&texts);
            let content = match (texts.is_empty(), files.is_empty()) {
                (true, _) => Pasted::Files(files),
                (false, true) => Pasted::Text(text),
                (false, false) => Pasted::Both { text, files },
            };
            let ended = attempt.end();
            ended.map(|()| answer(&room, &item, content, texts.len()))
        }
        Err(DaemonError::FileUnavailable) if is_near(&room, &item) => {
            attempt.end()?;
            Err(ClipboardError::Gone(item.machine).into())
        }
        Err(DaemonError::FileUnavailable | DaemonError::Net(NetError::Lost(_))) => {
            Err(ClipboardError::Interrupted(item.machine).into())
        }
        // Such as a full disk. It can continue once that is solved.
        Err(error) => Err(error),
    };
    drop(attempt);
    house.tell_all(&Activity::StatusChanged);
    result
}

async fn gather(
    house: &House,
    room: &Arc<Room>,
    parts: &[Attachment],
) -> Result<(Vec<String>, Vec<PathBuf>), DaemonError> {
    let texts = collect::texts(room, parts).await?;
    let files: Vec<_> = parts.iter().filter(|part| !part.is_text()).collect();
    let folder = house.pastes.profile.path(FOLDER);
    let names: Vec<_> = files.iter().map(|file| pasted::name(&file.hash)).collect();
    block_in_place(|| pasted::clean(&folder, &names, SystemTime::now()));
    let mut paths = Vec::new();
    for (file, name) in files.iter().zip(names) {
        let folder = folder.join(name);
        // Pasting twice must not leave numbered copies behind.
        if let Some(known) = pasted::known(&folder, &file.name, file.is_folder()) {
            paths.push(known);
            continue;
        }
        files::fetch(&room.hub, file).await?;
        block_in_place(|| std::fs::create_dir_all(&folder))?;
        paths.push(files::save(&room.hub, file, &folder, false)?);
    }
    Ok((texts, paths))
}

pub(crate) fn forget(house: &House) -> Result<(), DaemonError> {
    house.pastes.forget()?;
    house.tell_all(&Activity::StatusChanged);
    Ok(())
}

/// The clipboard belongs to the desktop, which this service may not reach.
pub(crate) fn ask_to_continue(house: &House) -> Result<(), DaemonError> {
    let record = house.pastes.record();
    let room = record.and_then(|record| room_of(house, &record));
    let room = room.ok_or(ClipboardError::NothingToContinue)?;
    room.hub.tell(Activity::ContinuePaste);
    Ok(())
}
