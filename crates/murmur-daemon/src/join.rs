//! Creates, finds, joins and leaves sessions.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use murmur_core::{Label, MachineId, VersionVector};
use murmur_net::{NetError, Peer};
use murmur_pair::{Context, Joiner, PairError, Verifier};
use murmur_proto::{FoundSession, HostMessage, JoinerMessage, Reply, Secret};
use tokio::{
    sync::watch,
    task::{JoinSet, block_in_place},
    time::{Instant, timeout, timeout_at},
};

use crate::{
    DaemonError,
    guard::blocking,
    hold::is_lasting,
    host::{UNSEEN, hear, say},
    hub::{Hub, Net, lock, now},
    nets,
    profile::{Enrolment, random},
    shared::{self, PASSWORD},
};

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// For the search. The other computer first asks its Tailscale who this one
/// is, and the first packets may take a detour.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(5);
const PAIR_TIMEOUT: Duration = Duration::from_secs(20);
/// Joining fails if nothing arrives for this long.
const STALLED: Duration = Duration::from_secs(20);

async fn stretch(password: Secret) -> Result<Vec<u8>, DaemonError> {
    let verifier = blocking(move || Verifier::create(&password.0)).await?;
    Ok(verifier.to_bytes().to_vec())
}

pub(crate) async fn create(
    hub: &Hub,
    name: Label,
    machine: Label,
    password: Secret,
) -> Result<(), DaemonError> {
    let _entering = hub.entering.lock().await;
    if hub.has_session() {
        return Err(DaemonError::AlreadyInSession);
    }
    let verifier = stretch(password).await?;
    // Without one, as with an old client, the session belongs to no net.
    let net = nets::refresh(hub).await;
    let enrolment = Enrolment {
        session: random()?,
        name,
        founder: hub.key.id(),
        introducer: None,
        storage_key: random()?,
    };
    enter(hub, &enrolment, || {
        hub.update(|engine| engine.found(machine, now()))?;
        if let Some(net) = net
            && let Some(name) = nets::suggested(&net)
        {
            hub.update(|engine| {
                engine.name_net(net, name.clone(), now())?;
                engine.move_session(&name, now())
            })?;
        }
        shared::change_here(hub, PASSWORD, verifier)
    })
}

/// Makes a session the current one. It is stored last, so that an interrupted
/// setup starts again from nothing, and so does one that failed.
fn enter(
    hub: &Hub,
    enrolment: &Enrolment,
    prepare: impl FnOnce() -> Result<(), DaemonError>,
) -> Result<(), DaemonError> {
    let result = block_in_place(|| {
        hub.profile.clear()?;
        hub.activate(enrolment.clone())?;
        prepare()?;
        hub.profile.enrol(enrolment)
    });
    if result.is_err() {
        hub.deactivate();
        hub.changed();
    }
    result
}

pub(crate) async fn change_password(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    let verifier = stretch(password).await?;
    shared::change_here(hub, PASSWORD, verifier)
}

pub(crate) async fn find(hub: &Arc<Hub>, net: &Net) -> Result<Reply, DaemonError> {
    let own = net.local_address()?;
    let mut probes = JoinSet::new();
    for address in hub.network.candidates().await? {
        if address != own {
            let net = net.clone();
            probes.spawn(async move {
                match timeout(SEARCH_TIMEOUT, describe(&net, address)).await {
                    Ok(Ok((_, session))) => Ok(Some(session)),
                    Ok(Err(DaemonError::NotOffered)) => Ok(None),
                    _ => Err(address),
                }
            });
        }
    }
    let (mut sessions, mut silent) = (Vec::new(), Vec::new());
    for answer in probes.join_all().await {
        match answer {
            Ok(session) => sessions.extend(session),
            Err(address) => silent.push(address),
        }
    }
    sessions.sort_by(|a, b| (&a.name, &a.machine).cmp(&(&b.name, &b.machine)));
    silent.sort();
    Ok(Reply::Sessions { sessions, silent })
}

async fn describe(
    net: &Net,
    address: SocketAddr,
) -> Result<(MachineId, FoundSession), DaemonError> {
    let peer = net.connect_to_pair(address).await?;
    let (mut send, mut receive) = open(&peer).await?;
    say(&mut send, &JoinerMessage::Describe).await?;
    let answer = hear(&mut receive).await;
    peer.connection.close(0_u32.into(), b"");
    match answer? {
        HostMessage::Offer {
            session,
            name,
            machine,
        } => Ok((
            peer.id,
            FoundSession {
                id: session,
                name,
                machine,
                address,
            },
        )),
        _ => Err(DaemonError::NotOffered),
    }
}

/// Finds out which machine is at an address, whether or not it has a session.
pub(crate) async fn identify(net: &Net, address: SocketAddr) -> Option<MachineId> {
    let peer = timeout(PROBE_TIMEOUT, net.connect_to_pair(address)).await;
    let peer = peer.ok()?.ok()?;
    peer.connection.close(0_u32.into(), b"");
    Some(peer.id)
}

pub(crate) async fn join(
    hub: &Arc<Hub>,
    net: &Net,
    through: SocketAddr,
    machine: Label,
    password: Secret,
) -> Result<(), DaemonError> {
    let entering = hub.entering.lock().await;
    if hub.has_session() {
        return Err(DaemonError::AlreadyInSession);
    }
    let described = timeout(PROBE_TIMEOUT, describe(net, through))
        .await
        .map_err(|_| NetError::Unreachable)?;
    let offered = match described {
        Ok((_, offer)) => Some(Offer::from(offer)),
        // It does not count this machine as its user's own. The Human named it
        // directly, so the password alone decides.
        Err(DaemonError::NotOffered) => None,
        Err(error) => return Err(error),
    };
    let peer = net.connect_to_pair(through).await?;
    let proved = timeout(PAIR_TIMEOUT, prove(hub, &peer, offered, machine, password)).await;
    peer.connection.close(0_u32.into(), b"");
    let (offer, founder) = proved.map_err(|_| NetError::Unreachable)??;
    let enrolment = Enrolment {
        session: offer.session,
        name: offer.name,
        founder,
        introducer: Some(peer.id),
        storage_key: random()?,
    };
    enter(hub, &enrolment, || Ok(()))?;
    drop(entering);
    hub.found(peer.id, through);
    hub.look.notify_one();
    arrival(hub.changes.subscribe(), || first_sync(hub, peer.id)).await
}

/// How far the first exchange with the session has come.
#[derive(Debug, PartialEq)]
enum Arrival<T> {
    Complete,
    /// Changes whenever something arrives.
    Partial(T),
}

fn first_sync(hub: &Hub, introducer: MachineId) -> Result<Arrival<VersionVector>, DaemonError> {
    if hub.machine_name(hub.key.id()).is_some() {
        return Ok(Arrival::Complete);
    }
    if let Some(hold) = lock(&hub.holds).get(&introducer)
        && let Some(problem) = hold.problem.clone().filter(is_lasting)
    {
        return Err(problem.about(None));
    }
    hub.with(|active| Ok::<_, DaemonError>(Arrival::Partial(active.engine.versions().clone())))
}

/// Waits until this machine's own entry, the newest, has arrived. A long
/// history may take its time, but something must arrive every now and then.
async fn arrival<T: PartialEq>(
    mut changes: watch::Receiver<u64>,
    look: impl Fn() -> Result<Arrival<T>, DaemonError>,
) -> Result<(), DaemonError> {
    let mut last = None;
    let mut deadline = Instant::now() + STALLED;
    loop {
        changes.borrow_and_update();
        let state = look()?;
        if state == Arrival::Complete {
            return Ok(());
        }
        if last.as_ref() != Some(&state) {
            deadline = Instant::now() + STALLED;
            last = Some(state);
        }
        match timeout_at(deadline, changes.changed()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) | Err(_) => return Err(DaemonError::JoinIncomplete),
        }
    }
}

/// The session a machine offers.
struct Offer {
    session: [u8; 16],
    name: Label,
}

impl From<FoundSession> for Offer {
    fn from(found: FoundSession) -> Self {
        Self {
            session: found.id,
            name: found.name,
        }
    }
}

/// Proves that the Human knows the password, and learns the session's founder.
/// The exchange also proves that the other machine belongs to a session with
/// this password, so what it says about the session afterwards can be believed.
async fn prove(
    hub: &Hub,
    peer: &Peer,
    offered: Option<Offer>,
    name: Label,
    password: Secret,
) -> Result<(Offer, MachineId), DaemonError> {
    let (mut send, mut receive) = open(peer).await?;
    let (joiner, request) = Joiner::start(&password.0)?;
    let start = if offered.is_some() {
        JoinerMessage::Join { request }
    } else {
        JoinerMessage::JoinUnseen { request }
    };
    say(&mut send, &start).await?;
    let response = match hear(&mut receive).await? {
        HostMessage::Challenge { response } => response,
        other => return Err(refusal(&other)),
    };
    let context = Context {
        session: offered.as_ref().map_or(UNSEEN, |offer| offer.session),
        joiner: hub.key.id(),
        responder: peer.id,
        channel: peer.channel_binding()?,
    };
    let (_, finalization) = blocking(move || joiner.finish(&response, &context)).await?;
    say(&mut send, &JoinerMessage::Prove { finalization, name }).await?;
    match (hear(&mut receive).await?, offered) {
        (HostMessage::Welcome { founder }, Some(offer)) => Ok((offer, founder)),
        (
            HostMessage::Admitted {
                session,
                name,
                founder,
            },
            None,
        ) => Ok((Offer { session, name }, founder)),
        (other, _) => Err(refusal(&other)),
    }
}

fn refusal(answer: &HostMessage) -> DaemonError {
    match answer {
        HostMessage::Throttled { retry_after_secs } => PairError::Throttled {
            retry_after_secs: *retry_after_secs,
        }
        .into(),
        HostMessage::Nothing => DaemonError::NotOffered,
        _ => PairError::Rejected.into(),
    }
}

async fn open(peer: &Peer) -> Result<(quinn::SendStream, quinn::RecvStream), DaemonError> {
    Ok(peer.connection.open_bi().await.map_err(NetError::from)?)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    /// Time is simulated here, so nothing really waits.
    #[tokio::test(start_paused = true)]
    async fn joining_waits_as_long_as_something_arrives() {
        let arrived = Arc::new(AtomicU64::new(0));
        let sender = watch::Sender::new(0);
        let changes = sender.subscribe();
        let count = arrived.clone();
        tokio::spawn(async move {
            for _ in 0..10 {
                tokio::time::sleep(STALLED * 3 / 4).await;
                count.fetch_add(1, Ordering::Relaxed);
                sender.send_modify(|n| *n += 1);
            }
            std::future::pending::<()>().await;
        });
        let started = Instant::now();
        let look = || match arrived.load(Ordering::Relaxed) {
            10 => Ok(Arrival::Complete),
            n => Ok(Arrival::Partial(n)),
        };
        assert_eq!(arrival(changes, look).await, Ok(()));
        assert!(started.elapsed() > STALLED * 7);
    }

    #[tokio::test(start_paused = true)]
    async fn joining_gives_up_when_nothing_more_arrives() {
        let sender = watch::Sender::new(0);
        let changes = sender.subscribe();
        tokio::spawn(async move {
            // Other changes are no progress.
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                sender.send_modify(|n| *n += 1);
            }
        });
        let started = Instant::now();
        let stuck = arrival(changes, || Ok(Arrival::Partial(3))).await;
        assert_eq!(stuck, Err(DaemonError::JoinIncomplete));
        assert!(started.elapsed() < STALLED * 2);
    }
}
