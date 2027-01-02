//! Moves attachments between machines, and deletes what is not needed.

mod progress;
mod serve;
mod stop;

use std::{
    collections::HashSet,
    fs::File,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use murmur_core::MachineId;
use murmur_engine::{EngineError, MAX_FILES, read_event};
use murmur_net::{NetError, Peer};
use murmur_proto::{
    Attachment, Direction, Event, FileAnswer, FileRequest, PeerAsk, WORK_PROTOCOL, WireEntry,
};
use murmur_store::{Blobs, CHUNK, Hash, StoreError, folder_size};
use quinn::RecvStream;
use tokio::{task::block_in_place, time::timeout};

use self::progress::Progress;
pub(crate) use self::{
    serve::answer_requests,
    stop::{Stops, again, cancel},
};
use crate::{
    DaemonError,
    host::{hear, say},
    hub::{Hub, lock, now},
    link, upkeep, versions,
};

const RECENT: usize = 200;
/// A machine that sends nothing for this long is given up, or it could occupy
/// all automatic downloads.
const STALLED: Duration = Duration::from_secs(120);
/// Lets messages through between two steps of a cleanup.
const PAUSE: Duration = Duration::from_millis(20);

/// Deletes files and history that exceed the limits or are not needed.
pub(crate) async fn clean(hub: &Arc<Hub>) -> Result<(), DaemonError> {
    // Files first, because without space the engine may be unable to write.
    clean_files(hub)?;
    while hub.with(|active| active.engine.clean(now()))? {
        tokio::time::sleep(PAUSE).await;
    }
    clean_files(hub)?;
    hub.changed();
    Ok(())
}

fn clean_files(hub: &Hub) -> Result<(), DaemonError> {
    let blobs = hub.blobs()?;
    let (mentioned, needed) = hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((engine.files_mentioned(), engine.files_needed()))
    })?;
    block_in_place(|| blobs.clean(&mentioned, &needed, SystemTime::now()))?;
    Ok(())
}

/// Stores files from this machine's disk so that they can be sent.
pub(crate) fn import(blobs: &Blobs, paths: &[PathBuf]) -> Result<Vec<Attachment>, DaemonError> {
    if paths.len() > MAX_FILES {
        return Err(EngineError::TooManyFiles(paths.len()).into());
    }
    let import_one = |path: &PathBuf| {
        let not_a_file = || DaemonError::NotAFile(path.clone());
        if path.is_absolute() && path.is_dir() {
            return import_folder(blobs, path);
        }
        if !path.is_absolute() || !path.is_file() {
            return Err(not_a_file());
        }
        let file = File::open(path).map_err(|_| not_a_file())?;
        let size = file.metadata().map_err(|_| not_a_file())?.len();
        if !blobs.has_space(size)? {
            return Err(StoreError::LowSpace.into());
        }
        let (hash, size) = blobs.import(file)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Ok(Attachment {
            hash,
            size,
            media_type: media_type(path).into(),
            name: name.into_owned(),
        })
    };
    block_in_place(|| paths.iter().map(import_one).collect())
}

fn import_folder(blobs: &Blobs, path: &Path) -> Result<Attachment, DaemonError> {
    let unreadable = |error: std::io::Error| StoreError::Unreadable(error.to_string());
    // Knows the name of a path that ends in `..`.
    let path = path.canonicalize().map_err(unreadable)?;
    let Some(name) = path.file_name() else {
        return Err(DaemonError::NotAFile(path));
    };
    if !blobs.has_space(folder_size(&path).map_err(unreadable)?)? {
        return Err(StoreError::LowSpace.into());
    }
    let packed = blobs.import_folder(&path)?;
    Ok(Attachment {
        hash: packed.hash,
        size: packed.size,
        media_type: Attachment::FOLDER.into(),
        name: name.to_string_lossy().into_owned(),
    })
}

/// Writes a file that is here into a folder. Returns where it is.
pub(crate) fn save(
    hub: &Hub,
    file: &Attachment,
    folder: &Path,
    packed: bool,
) -> Result<PathBuf, DaemonError> {
    let blobs = hub.blobs()?;
    let path = block_in_place(|| match (file.is_folder(), packed) {
        (true, false) => blobs.export_folder(&file.hash, folder, &file.name),
        (true, true) => blobs.export(&file.hash, folder, &format!("{}.tar", file.name)),
        (false, _) => blobs.export(&file.hash, folder, &file.name),
    });
    Ok(path?)
}

fn media_type(path: &Path) -> &'static str {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    match extension.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Attachments this machine should have: those on the clipboard and those sent
/// to its agents or to its Human.
fn wanted(hub: &Hub, author: MachineId, event: Event) -> Vec<Attachment> {
    match event {
        Event::Personal { .. } => hub
            .with(|active| Ok::<_, DaemonError>(active.engine.person_files(author, &event)))
            .unwrap_or_default(),
        Event::ClipFiles(files) => files,
        Event::Message(message) if message.machine == hub.key.id() => message.attachments,
        _ => Vec::new(),
    }
}

pub(crate) fn fetch_new(hub: &Arc<Hub>, entries: &[WireEntry]) {
    // The newest are wanted most.
    let events = entries.iter().rev();
    let events = events.filter_map(|entry| Some((entry.author, read_event(&entry.body)?)));
    let files = events.flat_map(|(author, event)| wanted(hub, author, event));
    let files = files.collect();
    fetch_in_background(hub, files);
}

/// Continues downloads that were interrupted by a restart or lost link.
pub(crate) fn fetch_missing(hub: &Arc<Hub>) {
    let files = recent(hub);
    fetch_in_background(hub, files);
}

/// Files this machine should have according to its history, newest first.
fn recent(hub: &Hub) -> Vec<Attachment> {
    let recent = hub.with(|active| active.engine.history(None, RECENT));
    let items = recent.unwrap_or_default().into_iter();
    let mut files: Vec<_> = items
        .flat_map(|item| wanted(hub, item.id.author, item.event))
        .collect();
    let of_people = hub.with(|active| active.engine.recent_person_files(RECENT));
    files.extend(of_people.unwrap_or_default());
    files
}

fn fetch_in_background(hub: &Arc<Hub>, mut files: Vec<Attachment>) {
    if files.is_empty() {
        return;
    }
    let task_hub = hub.clone();
    hub.spawn(async move {
        // Others may have been skipped because this task was busy, so it looks
        // again. That ends, since each time at least one more file is here.
        while fetch_all(&task_hub, &files).await {
            files = recent(&task_hub);
        }
    });
}

/// Fetches what there is room for. Returns whether any file arrived.
async fn fetch_all(hub: &Arc<Hub>, files: &[Attachment]) -> bool {
    // None of these may make room for another of them.
    let mut keep: HashSet<Hash> = files.iter().map(|file| file.hash).collect();
    let mut arrived = false;
    let Ok(limits) = upkeep::file_limits(hub) else {
        return false;
    };
    for file in files.iter().filter(|file| file.size <= limits.automatic) {
        match fetch_unasked(hub, file, &mut keep).await {
            Ok(is_new) => arrived |= is_new,
            // Tried again when a machine that has it connects.
            Err(DaemonError::FileUnavailable | DaemonError::Net(_) | DaemonError::Cancelled) => {}
            Err(error) => hub.problem(&error),
        }
    }
    arrived
}

async fn fetch_unasked(
    hub: &Arc<Hub>,
    file: &Attachment,
    keep: &mut HashSet<Hash>,
) -> Result<bool, DaemonError> {
    let blobs = hub.blobs()?;
    let is_unwanted = hub.stops.is_unwanted(&file.hash);
    if is_unwanted || blobs.contains(&file.hash) || blobs.was_evicted(&file.hash) {
        return Ok(false);
    }
    let Some(_claim) = Claim::take(hub, file.hash) else {
        return Ok(false);
    };
    keep.extend(needed(hub)?);
    let Ok(_space) = block_in_place(|| blobs.reserve_automatic(&file.hash, file.size, keep))?
    else {
        return Ok(false);
    };
    download(hub, &blobs, file).await?;
    Ok(true)
}

fn needed(hub: &Hub) -> Result<HashSet<Hash>, DaemonError> {
    hub.with(|active| Ok::<_, DaemonError>(active.engine.files_needed()))
}

/// Marks a file as being fetched until dropped.
struct Claim<'a>(&'a Hub, Hash);

impl<'a> Claim<'a> {
    fn take(hub: &'a Hub, hash: Hash) -> Option<Self> {
        let is_free = lock(&hub.fetching).insert(hash);
        is_free.then(|| Self(hub, hash))
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        lock(&self.0.fetching).remove(&self.1);
        self.0.changes.send_modify(|count| *count += 1);
    }
}

/// Gets a file someone asked for from any connected machine that has it.
/// Returns at once if it is already here.
pub(crate) async fn fetch(hub: &Arc<Hub>, file: &Attachment) -> Result<(), DaemonError> {
    hub.stops.want(&file.hash);
    let blobs = hub.blobs()?;
    let mut changes = hub.changes.subscribe();
    let _claim = loop {
        if blobs.contains(&file.hash) {
            return Ok(());
        }
        if let Some(claim) = Claim::take(hub, file.hash) {
            break claim;
        }
        if changes.changed().await.is_err() {
            return Err(DaemonError::FileUnavailable);
        }
    };
    let keep = needed(hub)?;
    let _space = block_in_place(|| blobs.reserve(&file.hash, file.size, &keep))?;
    download(hub, &blobs, file).await
}

async fn download(hub: &Hub, blobs: &Blobs, file: &Attachment) -> Result<(), DaemonError> {
    let peers: Vec<_> = lock(&hub.links).values().map(|l| l.peer.clone()).collect();
    let mut outcome = DaemonError::FileUnavailable;
    // Files are work, so they wait together with it.
    let peers = peers.into_iter();
    for peer in peers.filter(|peer| versions::may_work(hub, peer.id)) {
        let mut result = fetch_from(hub, blobs, &peer, file).await;
        if let Err(DaemonError::Store(StoreError::Damaged(_))) = result {
            // The part from an earlier attempt was bad. It is gone now.
            result = fetch_from(hub, blobs, &peer, file).await;
        }
        match result {
            Ok(()) => return Ok(()),
            Err(DaemonError::FileUnavailable) => {}
            Err(DaemonError::Cancelled) => return result,
            Err(error) => outcome = error,
        }
    }
    Err(outcome)
}

async fn fetch_from(
    hub: &Hub,
    blobs: &Blobs,
    peer: &Peer,
    file: &Attachment,
) -> Result<(), DaemonError> {
    // What a stream begins with depends on it.
    let protocol = link::protocol(hub, peer).await?;
    let (mut send, mut receive) = peer.connection.open_bi().await.map_err(NetError::from)?;
    let mut partial = block_in_place(|| blobs.receive(&file.hash))?;
    if partial.offset() > file.size {
        partial.discard();
        partial = blobs.receive(&file.hash)?;
    }
    let request = FileRequest {
        hash: file.hash,
        offset: partial.offset(),
    };
    if protocol >= WORK_PROTOCOL {
        say(&mut send, &PeerAsk::File(request.clone())).await?;
    } else {
        say(&mut send, &request).await?;
    }
    let answer = timeout(STALLED, hear::<FileAnswer>(&mut receive)).await;
    if !matches!(answer, Ok(Ok(FileAnswer::Follows))) {
        if partial.offset() == 0 {
            partial.discard();
        }
        return match answer {
            Ok(Err(error)) => Err(error),
            _ => Err(DaemonError::FileUnavailable),
        };
    }
    let mut progress = Progress::new(hub, peer, file, Direction::Receiving, request.offset);
    let id = progress.id();
    let copy = async {
        let mut buffer = vec![0; CHUNK];
        let mut left = file.size - request.offset;
        while left > 0 {
            let length = left.min(CHUNK as u64) as usize;
            let chunk = &mut buffer[..length];
            read_exact(&mut receive, chunk).await?;
            block_in_place(|| partial.push(chunk))?;
            left -= length as u64;
            progress.add(length);
        }
        Ok::<_, DaemonError>(())
    };
    let result = tokio::select! {
        result = copy => result,
        () = hub.stops.asked(id) => Err(DaemonError::Cancelled),
    };
    if let Err(error) = result {
        progress.stopped(file, &error);
        return Err(error);
    }
    if let Err(error) = block_in_place(|| blobs.finish(&file.hash, partial)) {
        let error = DaemonError::from(error);
        progress.stopped(file, &error);
        return Err(error);
    }
    progress.finish();
    Ok(())
}

async fn read_exact(receive: &mut RecvStream, buffer: &mut [u8]) -> Result<(), DaemonError> {
    let Ok(result) = timeout(STALLED, receive.read_exact(buffer)).await else {
        return Err(NetError::Lost("the file stopped arriving".into()).into());
    };
    Ok(result.map_err(|error| NetError::Lost(error.to_string()))?)
}

/// Looks a file up in the shared history.
pub(crate) fn find(hub: &Hub, hash: &Hash) -> Result<Option<Attachment>, DaemonError> {
    let own = hub.with(|active| Ok::<_, DaemonError>(active.engine.file(hash)))?;
    Ok(own.or_else(|| lock(&hub.borrowed).file(hash)))
}
