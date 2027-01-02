//! Gets a file from the machines that have it: a small one from the first of them, and a
//! large one from several at once, see `plan`. Each is only asked for the file from some
//! place on, as a download that goes on does it. The hash of the whole file is checked at
//! the end, whoever sent the parts.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use murmur_net::{NetError, Peer};
use murmur_proto::{Attachment, Direction, FileAnswer, FileRequest, PeerAsk, WORK_PROTOCOL};
use murmur_store::{Blobs, CHUNK, Partial, StoreError};
use quinn::{RecvStream, VarInt};
use tokio::{
    sync::Notify,
    task::block_in_place,
    time::{sleep, timeout},
};

use super::{
    STALLED,
    plan::{Plan, QUIET},
    progress::Progress,
};
use crate::{
    DaemonError,
    host::{hear, say},
    hub::{Hub, lock},
    link, versions,
};

/// Ends a file early, since the rest of it comes from another machine. So the one that
/// sends does not show this as a failure.
pub(super) const ENOUGH: VarInt = VarInt::from_u32(1);
/// Machines that send one file at the same time.
const AT_ONCE: usize = 4;
/// For less than this, in bytes, one machine is enough.
const SHARED_FROM: u64 = 8 * 1024 * 1024;
/// How often somebody with nothing to do looks whether there is something now.
const LOOK: Duration = Duration::from_millis(500);

pub(super) async fn download(
    hub: &Hub,
    blobs: &Blobs,
    file: &Attachment,
) -> Result<(), DaemonError> {
    let peers = lock(&hub.links).values().map(|l| l.peer.clone()).collect();
    let mut peers: VecDeque<Peer> = peers;
    let mut outcome = DaemonError::FileUnavailable;
    let mut is_damaged = false;
    while let Some(peer) = peers.pop_front() {
        // If one of several sent something wrong, each is tried alone.
        let others = || match is_damaged {
            true => VecDeque::new(),
            false => peers.clone(),
        };
        let mut result = fetch_from(hub, blobs, &peer, others(), file).await;
        if let Err(DaemonError::Store(StoreError::Damaged(_))) = result {
            // Or the part from an earlier attempt was bad. It is gone now.
            is_damaged = true;
            result = fetch_from(hub, blobs, &peer, VecDeque::new(), file).await;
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

/// What a machine sends of a file.
struct Incoming {
    receive: RecvStream,
    /// Whether all of the file is there.
    is_over: Arc<AtomicBool>,
}

impl Incoming {
    fn stop(mut self) {
        // It fails only if nothing more comes anyway.
        let _ = self.receive.stop(ENOUGH);
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        if self.is_over.load(Ordering::Relaxed) {
            let _ = self.receive.stop(ENOUGH);
        }
    }
}

/// Asks a machine for a file from a place on. `FileUnavailable` if it does not have it.
async fn ask(
    hub: &Hub,
    peer: &Peer,
    file: &Attachment,
    offset: u64,
    is_over: &Arc<AtomicBool>,
) -> Result<Incoming, DaemonError> {
    // Files are work, so they wait together with it.
    if !versions::may_work(hub, peer.id) {
        return Err(DaemonError::FileUnavailable);
    }
    // What a stream begins with depends on it.
    let protocol = link::protocol(hub, peer).await?;
    let (mut send, receive) = peer.connection.open_bi().await.map_err(NetError::from)?;
    let mut incoming = Incoming {
        receive,
        is_over: is_over.clone(),
    };
    let request = FileRequest {
        hash: file.hash,
        offset,
    };
    if protocol >= WORK_PROTOCOL {
        say(&mut send, &PeerAsk::File(request)).await?;
    } else {
        say(&mut send, &request).await?;
    }
    match timeout(STALLED, hear::<FileAnswer>(&mut incoming.receive)).await {
        Ok(Ok(FileAnswer::Follows)) => Ok(incoming),
        Ok(Err(error)) => Err(error),
        _ => Err(DaemonError::FileUnavailable),
    }
}

/// Gets a file from this machine, if it has it, with the help of the others.
async fn fetch_from(
    hub: &Hub,
    blobs: &Blobs,
    peer: &Peer,
    others: VecDeque<Peer>,
    file: &Attachment,
) -> Result<(), DaemonError> {
    let chunks = file.size.div_ceil(CHUNK as u64);
    let mut partial = block_in_place(|| blobs.receive(&file.hash))?;
    if partial.offset() > file.size {
        partial.discard();
        partial = blobs.receive(&file.hash)?;
    }
    let missing = partial.missing(chunks);
    let from = missing.first().map_or(chunks, |first| first.start);
    let is_over = Arc::new(AtomicBool::new(false));
    let offset = from * CHUNK as u64;
    let first = match ask(hub, peer, file, offset, &is_over).await {
        Ok(first) => first,
        Err(error) => {
            if missing
                .iter()
                .map(|range| range.end - range.start)
                .sum::<u64>()
                == chunks
            {
                partial.discard();
            }
            return Err(error);
        }
    };
    let left = missing.iter().map(|range| range.end - range.start);
    let left = (left.sum::<u64>() * CHUNK as u64).min(file.size);
    let progress = Progress::new(hub, peer, file, Direction::Receiving, file.size - left);
    let id = progress.id();
    let mut plan = Plan::new(missing);
    plan.take(0, from, Instant::now());
    let download = Download {
        hub,
        file,
        partial: Mutex::new(partial),
        plan: Mutex::new(plan),
        progress: Mutex::new(progress),
        others: Mutex::new(match left < SHARED_FROM {
            true => VecDeque::new(),
            false => others,
        }),
        asking: tokio::sync::Mutex::new(()),
        taken: Default::default(),
        is_over,
        over: Notify::new(),
    };
    let result = tokio::select! {
        result = download.run(peer, first) => result,
        () = hub.stops.asked(id) => Err(DaemonError::Cancelled),
    };
    let progress = download.progress.into_inner();
    let progress = progress.unwrap_or_else(PoisonError::into_inner);
    let partial = download.partial.into_inner();
    let partial = partial.unwrap_or_else(PoisonError::into_inner);
    let result = result.and_then(|()| {
        block_in_place(|| blobs.finish(&file.hash, partial)).map_err(DaemonError::from)
    });
    match result {
        Ok(()) => progress.finish(),
        Err(ref error) => progress.stopped(file, error),
    }
    result
}

/// Why a machine sends nothing more.
enum Ended {
    /// It was silent, and another one got what it should send. It may be asked again.
    Quiet,
    Failed(DaemonError),
}

/// One file on its way. All parts of it run in one task, so nothing happens between two
/// steps without an `await`.
struct Download<'a> {
    hub: &'a Hub,
    file: &'a Attachment,
    partial: Mutex<Partial<'a>>,
    plan: Mutex<Plan>,
    progress: Mutex<Progress<'a>>,
    /// Machines that were not asked yet.
    others: Mutex<VecDeque<Peer>>,
    /// Held while asking, so that no two ask for the same part.
    asking: tokio::sync::Mutex<()>,
    /// Tells somebody that the run may have gone to another one.
    taken: [Notify; AT_ONCE],
    is_over: Arc<AtomicBool>,
    over: Notify,
}

impl Download<'_> {
    async fn run(&self, peer: &Peer, first: Incoming) -> Result<(), DaemonError> {
        let lanes = async {
            tokio::try_join!(
                self.lane(0, Some((peer.clone(), first))),
                self.lane(1, None),
                self.lane(2, None),
                self.lane(3, None),
            )
        };
        let failure = tokio::select! {
            ended = lanes => ended?.0,
            // Nobody has to wait for a machine that does not answer.
            () = self.over.notified() => None,
        };
        match lock(&self.plan).is_done() {
            true => Ok(()),
            false => Err(failure.unwrap_or(DaemonError::FileUnavailable)),
        }
    }

    /// Gets parts from one machine after the other, until there are no more parts or no
    /// more machines. Returns what the last one failed with, and fails itself only if
    /// the file cannot be written here.
    async fn lane(
        &self,
        who: usize,
        mut begun: Option<(Peer, Incoming)>,
    ) -> Result<Option<DaemonError>, DaemonError> {
        let mut failure = None;
        loop {
            let (peer, incoming) = match begun.take() {
                Some((peer, incoming)) => (peer, Some(incoming)),
                None => {
                    let next = lock(&self.others).pop_front();
                    let Some(peer) = next else {
                        return Ok(failure);
                    };
                    (peer, None)
                }
            };
            match self.receive_from(who, &peer, incoming).await {
                Ok(()) => return Ok(None),
                Err(Ended::Quiet) => {
                    lock(&self.others).push_back(peer);
                    sleep(LOOK).await;
                }
                Err(Ended::Failed(error @ DaemonError::Store(_))) => return Err(error),
                Err(Ended::Failed(error)) => failure = Some(error),
            }
            lock(&self.plan).give_back(who);
        }
    }

    async fn receive_from(
        &self,
        who: usize,
        peer: &Peer,
        mut incoming: Option<Incoming>,
    ) -> Result<(), Ended> {
        loop {
            let incoming = match incoming.take() {
                Some(incoming) => incoming,
                None => match self.more(who, peer).await? {
                    Some(incoming) => incoming,
                    None => return Ok(()),
                },
            };
            self.read(who, incoming).await?;
        }
    }

    /// Asks this machine for another part. `None` once nothing is missing.
    async fn more(&self, who: usize, peer: &Peer) -> Result<Option<Incoming>, Ended> {
        let _turn = self.asking.lock().await;
        loop {
            let next = {
                let plan = lock(&self.plan);
                if plan.is_done() {
                    return Ok(None);
                }
                plan.next(Instant::now())
            };
            let Some(from) = next else {
                sleep(LOOK).await;
                continue;
            };
            let offset = from * CHUNK as u64;
            let asked = ask(self.hub, peer, self.file, offset, &self.is_over);
            let incoming = match timeout(QUIET, asked).await {
                Ok(answer) => answer.map_err(Ended::Failed)?,
                Err(_) => return Err(Ended::Failed(DaemonError::FileUnavailable)),
            };
            let taken = lock(&self.plan).take(who, from, Instant::now());
            match taken {
                // It came from somebody else before the answer.
                None => incoming.stop(),
                Some(from_whom) => {
                    if let Some(taken) = from_whom.and_then(|other| self.taken.get(other)) {
                        taken.notify_one();
                    }
                    return Ok(Some(incoming));
                }
            }
        }
    }

    /// Writes what comes, until the part is complete or went to another machine.
    async fn read(&self, who: usize, mut incoming: Incoming) -> Result<(), Ended> {
        let mut buffer = vec![0; CHUNK];
        loop {
            let wanted = lock(&self.plan).wanted(who);
            let Some(number) = wanted else {
                if lock(&self.plan).is_done() {
                    self.is_over.store(true, Ordering::Relaxed);
                    self.over.notify_one();
                }
                incoming.stop();
                return Ok(());
            };
            let left = self.file.size - number * CHUNK as u64;
            let length = left.min(CHUNK as u64) as usize;
            let chunk = &mut buffer[..length];
            tokio::select! {
                read = read_exact(&mut incoming.receive, chunk) => read.map_err(Ended::Failed)?,
                () = self.lost_run(who) => {
                    incoming.stop();
                    return Err(Ended::Quiet);
                }
            }
            let written = block_in_place(|| lock(&self.partial).put(number, chunk));
            written.map_err(|error| Ended::Failed(error.into()))?;
            lock(&self.plan).came(who, Instant::now());
            lock(&self.progress).add(length);
        }
    }

    /// Returns once another machine got what `who` waits for.
    async fn lost_run(&self, who: usize) {
        let Some(taken) = self.taken.get(who) else {
            return std::future::pending().await;
        };
        loop {
            taken.notified().await;
            // It may have been about a run before this one.
            if !lock(&self.plan).has_run(who) {
                return;
            }
        }
    }
}

async fn read_exact(receive: &mut RecvStream, buffer: &mut [u8]) -> Result<(), DaemonError> {
    let Ok(result) = timeout(STALLED, receive.read_exact(buffer)).await else {
        return Err(NetError::Lost("the file stopped arriving".into()).into());
    };
    Ok(result.map_err(|error| NetError::Lost(error.to_string()))?)
}
