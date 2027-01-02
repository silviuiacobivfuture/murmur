//! One connection to another machine, from its start to its end.

use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use murmur_net::{NetError, Peer};
use murmur_proto::{GUESTS_PROTOCOL, Greeting, Outdated};
use tokio::time::{sleep, timeout};

use crate::{
    DaemonError,
    exchange::{hello, receive_changes, send_changes},
    files,
    hold::{USEFUL, is_lasting},
    host::{hear, say},
    hub::{Hub, lock, now},
    log, nets,
    relay::Known,
    start,
};

/// Two machines that dial each other at once must agree on which connection to
/// keep. After this long, a new connection means the old one is dead.
const SIMULTANEOUS: Duration = Duration::from_secs(4);
const GREETING_TIMEOUT: Duration = Duration::from_secs(10);
/// A removed machine is told so, but keeps its connection no longer than this.
pub(crate) const GOODBYE: Duration = Duration::from_secs(2);

pub(crate) struct Link {
    pub(crate) peer: Peer,
    pub(crate) since: Instant,
    pub(crate) dialled: bool,
    /// Whether the other machine has shown that it accepts this one.
    pub(crate) greeted: bool,
    /// What the other machine's clock showed, and when.
    pub(crate) clock: Option<(Instant, u64)>,
    pub(crate) known: Option<Arc<Known>>,
    /// Once they agreed on one.
    pub(crate) protocol: Option<u16>,
    /// Which murmur it says it has. Empty if it cannot say so.
    pub(crate) version: Option<String>,
}

impl Link {
    /// How far the two clocks are apart now, in milliseconds.
    pub(crate) fn skew(&self) -> Option<u64> {
        self.ahead().map(i64::unsigned_abs)
    }

    /// The same, and less than 0 if the other clock is behind.
    pub(crate) fn ahead(&self) -> Option<i64> {
        let (at, clock) = self.clock?;
        let clock = clock.saturating_add(at.elapsed().as_millis() as u64);
        Some(clock.saturating_sub(now()) as i64 - now().saturating_sub(clock) as i64)
    }
}

/// Adopts a connection to a member and serves it on its own task.
pub(crate) fn start(hub: &Arc<Hub>, peer: Peer, dialled: bool) {
    if !nets::may_link(hub, peer.id, dialled) {
        peer.connection.close(0_u32.into(), b"other net");
        return;
    }
    {
        let mut links = lock(&hub.links);
        if let Some(current) = links.get(&peer.id) {
            let should_be_dialled = hub.key.id() < peer.id;
            let replace = current.since.elapsed() > SIMULTANEOUS
                || current.peer.connection.close_reason().is_some()
                || (dialled == should_be_dialled && current.dialled != should_be_dialled);
            if !replace {
                peer.connection.close(0_u32.into(), b"duplicate");
                return;
            }
            current.peer.connection.close(0_u32.into(), b"replaced");
        }
        let link = Link {
            peer: peer.clone(),
            since: Instant::now(),
            dialled,
            greeted: false,
            clock: None,
            known: None,
            protocol: None,
            version: None,
        };
        links.insert(peer.id, link);
    }
    hub.found(peer.id, peer.connection.remote_address());
    hub.changed();
    let task_hub = hub.clone();
    hub.spawn(async move {
        let result = serve(&task_hub, &peer).await;
        finish(&task_hub, &peer, result.err());
    });
}

/// Closes a connection, and decides when to try again.
fn finish(hub: &Hub, peer: &Peer, error: Option<DaemonError>) {
    let why = error.clone();
    let problem = match error {
        Some(DaemonError::Net(NetError::Lost(_) | NetError::Unreachable)) => {
            // The other machine may have said why it closed the connection.
            let end = peer.end().map(DaemonError::Net);
            end.filter(is_lasting)
        }
        other => other,
    };
    if let Some(DaemonError::Net(NetError::Outdated { here })) = problem {
        peer.close_outdated(here);
    }
    peer.connection.close(0_u32.into(), b"");

    let stable = peer.connection.stable_id();
    let ended = {
        let mut links = lock(&hub.links);
        let is_current = links
            .get(&peer.id)
            .is_some_and(|link| link.peer.connection.stable_id() == stable);
        is_current.then(|| links.remove(&peer.id)).flatten()
    };
    if let Some(link) = &ended {
        hub.fleet.left(peer.id);
        if matches!(
            why,
            Some(DaemonError::Net(NetError::Lost(_) | NetError::Unreachable))
        ) {
            start::cut(hub);
        }
        if link.protocol.is_some() {
            hub.log_end(peer.id, link.since.elapsed(), why.as_ref());
        }
    }
    if problem == Some(DaemonError::Removed) {
        if !hub.told_removed.swap(true, Ordering::Relaxed) {
            hub.problem(&DaemonError::Removed);
        }
    } else if let Some(link) = ended {
        hold_off(hub, peer, problem, link.since.elapsed());
    }
    hub.changed();
    hub.look.notify_one();
}

/// Waits before the next attempt unless the connection was useful, and shows a
/// new problem once.
fn hold_off(hub: &Hub, peer: &Peer, problem: Option<DaemonError>, lasted: Duration) {
    let others_accept = lock(&hub.links).values().any(|link| link.greeted);
    let refused = |problem: &Option<DaemonError>| {
        matches!(problem, Some(DaemonError::Net(NetError::NotMember)))
    };
    let show = {
        let mut holds = lock(&hub.holds);
        if lasted >= USEFUL {
            holds.remove(&peer.id);
            if problem.is_none() {
                return;
            }
        }
        let known = holds
            .values()
            .any(|hold| hold.told && refused(&hold.problem));
        let hold = holds.entry(peer.id).or_default();
        let is_new = problem.is_some();
        hold.fail(problem, Instant::now());
        // While another machine accepts this one, a refusal only means that
        // the refusing machine has some catching up to do.
        let quiet = refused(&hold.problem) && (known || others_accept);
        let show = is_new && !hold.told && !quiet;
        hold.told |= show;
        show.then(|| hold.problem.clone()).flatten()
    };
    if let Some(problem) = show {
        hub.problem(&problem.about(hub.machine_name(peer.id)));
    }
}

async fn serve(hub: &Arc<Hub>, peer: &Peer) -> Result<(), DaemonError> {
    let greeted = timeout(GREETING_TIMEOUT, greet(hub, peer)).await;
    let (send, receive, protocol, known) = greeted.map_err(|_| NetError::Unreachable)??;
    let received = receive_changes(hub, peer, &known, receive);
    tokio::pin!(received);
    let ended = tokio::select! {
        result = &mut received => return result,
        result = send_changes(hub, peer, &known, send, protocol) => result,
        result = answer_files(hub, peer, protocol) => result,
        // Ends the connection even if the other machine stops reading.
        () = async { removed(hub, peer).await; sleep(GOODBYE).await } => Ok(()),
        () = outgrown(hub, protocol) => Err(NetError::Outdated { here: false }.into()),
    };
    // The last thing the other machine said may be here, but not read yet. It
    // can be that this one was removed. Nothing more can arrive, so this ends.
    if peer.connection.close_reason().is_some() {
        return received.await;
    }
    ended
}

/// Opens the streams for messages, and agrees on a protocol.
async fn greet(
    hub: &Hub,
    peer: &Peer,
) -> Result<(quinn::SendStream, quinn::RecvStream, u16, Arc<Known>), DaemonError> {
    let mut send = peer.connection.open_uni().await.map_err(NetError::from)?;
    // A higher priority keeps messages ahead of file contents.
    let _ = send.set_priority(1);
    say(&mut send, &Greeting::OWN).await?;
    let (hello, versions) = hello(hub)?;
    say(&mut send, &hello).await?;
    let known = Known::new(versions);
    if let Some(link) = lock(&hub.links).get_mut(&peer.id)
        && link.peer.connection.stable_id() == peer.connection.stable_id()
    {
        link.known = Some(known.clone());
    }
    let mut receive = peer.connection.accept_uni().await.map_err(NetError::from)?;
    let theirs: Greeting = hear(&mut receive).await?;
    match Greeting::OWN.agree(theirs) {
        Ok(protocol) if is_outgrown(hub, protocol) => {
            Err(NetError::Outdated { here: false }.into())
        }
        Ok(protocol) => {
            if let Some(link) = lock(&hub.links).get_mut(&peer.id) {
                link.protocol = Some(protocol);
            }
            let name = hub.machine_name(peer.id);
            hub.log(log::connected(name, peer_dialled(hub, peer)));
            // For those who wait in `protocol`.
            hub.changes.send_modify(|count| *count += 1);
            Ok((send, receive, protocol, known))
        }
        Err(outdated) => {
            let here = outdated == Outdated::This;
            Err(NetError::Outdated { here }.into())
        }
    }
}

fn peer_dialled(hub: &Hub, peer: &Peer) -> bool {
    lock(&hub.links)
        .get(&peer.id)
        .is_some_and(|link| link.dialled)
}

/// What this machine and the other one agreed on. Waits for it if the connection
/// has only just begun.
pub(crate) async fn protocol(hub: &Hub, peer: &Peer) -> Result<u16, DaemonError> {
    let mut changes = hub.changes.subscribe();
    let agreed = async {
        loop {
            changes.borrow_and_update();
            let found = lock(&hub.links).get(&peer.id).map(|link| link.protocol);
            match found {
                Some(Some(protocol)) => return Some(protocol),
                Some(None) if changes.changed().await.is_ok() => {}
                _ => return None,
            }
        }
    };
    let agreed = timeout(GREETING_TIMEOUT, agreed).await.ok().flatten();
    agreed.ok_or_else(|| NetError::Unreachable.into())
}

/// Whether the other machine is too old for a room with invited Humans. It
/// would pass on everything to everyone.
fn is_outgrown(hub: &Hub, protocol: u16) -> bool {
    let has_guests = hub.with(|active| Ok::<_, DaemonError>(active.engine.has_guests()));
    protocol < GUESTS_PROTOCOL && has_guests.unwrap_or(false)
}

async fn outgrown(hub: &Hub, protocol: u16) {
    let mut changes = hub.changes.subscribe();
    while !is_outgrown(hub, protocol) {
        if protocol >= GUESTS_PROTOCOL || changes.changed().await.is_err() {
            return std::future::pending().await;
        }
    }
}

/// Completes once the other machine is no longer trusted, or not on this net.
async fn removed(hub: &Hub, peer: &Peer) {
    let mut changes = hub.changes.subscribe();
    loop {
        changes.borrow_and_update();
        if !hub.trusts(peer.id) || !nets::may_stay(hub, peer.id) || changes.changed().await.is_err()
        {
            return;
        }
    }
}

/// Serves files only for as long as the other machine is trusted.
async fn answer_files(hub: &Arc<Hub>, peer: &Peer, protocol: u16) -> Result<(), DaemonError> {
    tokio::select! {
        result = files::answer_requests(hub, peer, protocol) => result,
        () = removed(hub, peer) => std::future::pending().await,
    }
}
