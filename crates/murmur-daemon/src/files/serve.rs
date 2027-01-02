//! Answers what other machines ask for on streams of their own: files, and what
//! an agent did.

use std::sync::Arc;

use murmur_net::{NetError, PARALLEL_FILES, Peer};
use murmur_proto::{
    Direction, FileAnswer, FileRequest, PeerAsk, WORK_PROTOCOL, WorkAnswer, WorkRefusal,
};
use quinn::{RecvStream, SendStream, WriteError};
use tokio::{sync::Semaphore, task::block_in_place, time::timeout};

use super::{STALLED, find, progress::Progress, receive::ENOUGH};
use crate::{
    DaemonError,
    host::{hear, say},
    hub::{Active, Hub, now},
    human, versions, work,
};

/// Serves one machine until its connection closes. The connection limits how
/// many streams there can be.
pub(crate) async fn answer_requests(
    hub: &Arc<Hub>,
    peer: &Peer,
    protocol: u16,
) -> Result<(), DaemonError> {
    let slots = Arc::new(Semaphore::new(PARALLEL_FILES as usize));
    loop {
        let stream = peer.connection.accept_bi().await.map_err(NetError::from)?;
        let (task_hub, peer, slots) = (hub.clone(), peer.clone(), slots.clone());
        hub.spawn(async move {
            // The other machine notices a cut-off answer and asks again.
            let _ = answer(&task_hub, &peer, protocol, &slots, stream).await;
        });
    }
}

async fn answer(
    hub: &Arc<Hub>,
    peer: &Peer,
    protocol: u16,
    slots: &Semaphore,
    (mut send, mut receive): (SendStream, RecvStream),
) -> Result<(), DaemonError> {
    let asked = async {
        if protocol >= WORK_PROTOCOL {
            hear::<PeerAsk>(&mut receive).await
        } else {
            hear(&mut receive).await.map(PeerAsk::File)
        }
    };
    let Ok(asked) = timeout(STALLED, asked).await else {
        return Err(DaemonError::FileUnavailable);
    };
    match asked? {
        // An older machine does not know the rule. It asks again after its update.
        PeerAsk::File(_) if !versions::may_work_soon(hub, peer.id).await => {
            say(&mut send, &FileAnswer::Missing).await
        }
        PeerAsk::Work(_) if !versions::may_work_soon(hub, peer.id).await => {
            say(&mut send, &WorkAnswer::Refused(WorkRefusal::Busy)).await
        }
        // It looks at the versions itself, and says what is wrong.
        PeerAsk::Proven(opening) => {
            versions::may_work_soon(hub, peer.id).await;
            human::answer(hub, peer, opening, (&mut send, &mut receive)).await
        }
        PeerAsk::File(request) => {
            // The semaphore is never closed.
            let Ok(_slot) = slots.acquire().await else {
                return Ok(());
            };
            answer_file(hub, peer, &request, send).await
        }
        // Waits for new entries, so it must not take the place of a file.
        PeerAsk::Work(ask) => {
            let answer = work::answer(hub, peer, &ask).await;
            say(&mut send, &answer).await?;
            let _ = send.finish();
            Ok(())
        }
    }
}

async fn answer_file(
    hub: &Hub,
    peer: &Peer,
    request: &FileRequest,
    mut send: SendStream,
) -> Result<(), DaemonError> {
    // It may have been removed since it connected.
    if !hub.trusts(peer.id) {
        return say(&mut send, &FileAnswer::Missing).await;
    }
    let blobs = hub.blobs()?;
    let may_fetch = |active: &mut Active| {
        let may = active.engine.may_fetch(&request.hash, peer.id, now());
        Ok::<_, DaemonError>(may)
    };
    let is_here = hub.with(may_fetch)? && blobs.contains(&request.hash);
    let Some(file) = find(hub, &request.hash)?.filter(|_| is_here) else {
        return say(&mut send, &FileAnswer::Missing).await;
    };
    let mut reader = block_in_place(|| blobs.read(&request.hash))?;
    reader.seek(request.offset)?;
    let _ = send.set_priority(-1);
    say(&mut send, &FileAnswer::Follows).await?;
    let mut progress = Progress::new(hub, peer, &file, Direction::Sending, request.offset);
    let id = progress.id();
    let copy = async {
        while let Some(chunk) = block_in_place(|| reader.next_chunk())? {
            // The access of a guest can end meanwhile.
            if !hub.trusts(peer.id) || !hub.with(may_fetch)? {
                return Err(DaemonError::FileUnavailable);
            }
            let Ok(sent) = timeout(STALLED, send.write_all(&chunk)).await else {
                return Err(NetError::Lost("the file is not being read".into()).into());
            };
            match sent {
                // The rest comes from another machine.
                Err(WriteError::Stopped(ENOUGH)) => return Ok(false),
                sent => sent.map_err(|error| NetError::Lost(error.to_string()))?,
            }
            progress.add(chunk.len());
        }
        Ok(true)
    };
    let result = tokio::select! {
        result = copy => result,
        () = hub.stops.asked(id) => Err(DaemonError::Cancelled),
    };
    match result {
        Ok(true) => {
            let _ = send.finish();
            progress.finish();
            Ok(())
        }
        Ok(false) => {
            progress.shared();
            Ok(())
        }
        Err(error) => {
            progress.stopped(&file, &error);
            Err(error)
        }
    }
}
