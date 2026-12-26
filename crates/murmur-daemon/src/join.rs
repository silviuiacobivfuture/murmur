//! Creates and joins sessions.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use murmur_core::{Label, MachineId, VersionVector};
use murmur_net::{NetError, Peer};
use murmur_pair::{Context, Joiner, PairError, Verifier};
use murmur_proto::{FoundSession, HostMessage, HumanId, Invitation, JoinerMessage, Secret};
use tokio::{
    sync::watch,
    task::block_in_place,
    time::{Instant, timeout, timeout_at},
};

use crate::{
    DaemonError, InvitationError, find,
    guard::blocking,
    hold::is_lasting,
    host::{UNSEEN, hear, say},
    hub::{Hub, Net, lock, now},
    nets,
    profile::{Enrolment, random},
    shared::{self, PASSWORD},
};

pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const PAIR_TIMEOUT: Duration = Duration::from_secs(20);
/// Joining fails if nothing arrives for this long.
const STALLED: Duration = Duration::from_secs(20);

async fn stretch(password: Secret) -> Result<Vec<u8>, DaemonError> {
    let verifier = blocking(move || Verifier::create(&password.0)).await?;
    Ok(verifier.to_bytes().to_vec())
}

pub(crate) async fn create(
    hub: &Hub,
    net: &Net,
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
    let on = nets::refresh(hub).await;
    let enrolment = Enrolment {
        session: random()?,
        name,
        founder: hub.key.id(),
        introducer: None,
        storage_key: random()?,
    };
    enter(hub, net, &enrolment, || {
        hub.update(|engine| engine.found(machine, now()))?;
        if let Some(on) = on
            && let Some(name) = nets::suggested(&on)
        {
            hub.update(|engine| {
                engine.name_net(on, name.clone(), now())?;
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
    net: &Net,
    enrolment: &Enrolment,
    prepare: impl FnOnce() -> Result<(), DaemonError>,
) -> Result<(), DaemonError> {
    let result = block_in_place(|| {
        hub.profile.clear()?;
        hub.activate(enrolment.clone())?;
        net.serve(Some(&enrolment.session));
        prepare()?;
        hub.profile.enrol(enrolment)
    });
    if result.is_err() {
        net.serve(None);
        hub.deactivate();
        hub.changed();
    }
    result
}

pub(crate) async fn change_password(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    let verifier = stretch(password).await?;
    shared::change_here(hub, PASSWORD, verifier)
}

/// Which session to join, and where. Without a session, the one offered there.
pub(crate) struct Destination {
    pub(crate) through: SocketAddr,
    pub(crate) session: Option<[u8; 16]>,
}

/// How a joiner shows that it may.
enum With {
    /// The session is known, unless the other machine did not offer it.
    Password(Option<Offer>, Secret),
    Invitation(Invitation),
}

/// `known` are the sessions that this machine is in already.
pub(crate) async fn join(
    hub: &Arc<Hub>,
    net: &Net,
    to: Destination,
    machine: Label,
    password: Secret,
    known: Vec<[u8; 16]>,
) -> Result<(), DaemonError> {
    let through = to.through;
    let described = timeout(PROBE_TIMEOUT, find::describe(net, through))
        .await
        .map_err(|_| NetError::Unreachable)?;
    let offered = match described {
        Ok(offers) => {
            let mut offers = offers.into_iter();
            // Without a choice, the first that is new here.
            let wanted = offers.find(|offer| match &to.session {
                Some(id) => offer.id == *id,
                None => !known.contains(&offer.id),
            });
            let offer = wanted.ok_or(match to.session {
                Some(_) => DaemonError::NotOffered,
                None => DaemonError::AlreadyInSession,
            })?;
            Some(Offer::from(offer))
        }
        // It does not count this machine as its user's own. The Human named it
        // directly, so the password alone decides.
        Err(DaemonError::NotOffered) => None,
        Err(error) => return Err(error),
    };
    let session = offered.as_ref().map(|offer| offer.session);
    let with = With::Password(offered, password);
    come_in(hub, net, (through, session), machine, with, known).await
}

/// Joins the session of another Human, or one that this one was invited to.
pub(crate) async fn accept(
    hub: &Arc<Hub>,
    net: &Net,
    invitation: Invitation,
    machine: Label,
    known: Vec<[u8; 16]>,
) -> Result<(), DaemonError> {
    let at = (invitation.through, Some(invitation.session));
    let with = With::Invitation(invitation);
    come_in(hub, net, at, machine, with, known).await
}

async fn come_in(
    hub: &Arc<Hub>,
    net: &Net,
    (through, session): (SocketAddr, Option<[u8; 16]>),
    machine: Label,
    with: With,
    known: Vec<[u8; 16]>,
) -> Result<(), DaemonError> {
    let entering = hub.entering.lock().await;
    if hub.has_session() || session.is_some_and(|id| known.contains(&id)) {
        return Err(DaemonError::AlreadyInSession);
    }
    let connected = timeout(PAIR_TIMEOUT, net.connect_to_pair(through, session.as_ref())).await;
    let peer = connected.map_err(|_| NetError::Unreachable)??;
    let proved = timeout(PAIR_TIMEOUT, prove(hub, &peer, with, machine)).await;
    peer.connection.close(0_u32.into(), b"");
    let (offer, founder, human) = proved.map_err(|_| NetError::Unreachable)??;
    // It may only now be known which one it is.
    if known.contains(&offer.session) {
        return Err(DaemonError::AlreadyInSession);
    }
    let enrolment = Enrolment {
        session: offer.session,
        name: offer.name,
        founder,
        introducer: Some(peer.id),
        storage_key: random()?,
    };
    // Before it hears anything, so that it is this Human's or not in it at all.
    enter(hub, net, &enrolment, || match human {
        Some(human) => hub.update(|engine| engine.declare(human, now())),
        None => Ok(()),
    })?;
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

/// Proves that the Human knows the password or has an invitation. Learns the
/// session's founder, and for an invitation whose machine this becomes.
/// The exchange also proves that the other machine belongs to a session with
/// this password, so what it says about the session afterwards can be believed.
async fn prove(
    hub: &Hub,
    peer: &Peer,
    with: With,
    name: Label,
) -> Result<(Offer, MachineId, Option<HumanId>), DaemonError> {
    let (mut send, mut receive) = open(peer).await?;
    let password = match &with {
        With::Password(_, password) => password.clone(),
        With::Invitation(invitation) => invitation.password(),
    };
    let (joiner, request) = Joiner::start(&password.0)?;
    let is_own = matches!(&with, With::Invitation(Invitation { is_own: true, .. }));
    let is_new = matches!(&with, With::Invitation(_)) && !is_own;
    let (start, offered) = match with {
        With::Password(Some(offer), _) => (JoinerMessage::Join { request }, Some(offer)),
        With::Password(None, _) => (JoinerMessage::JoinUnseen { request }, None),
        With::Invitation(Invitation { id, .. }) => {
            (JoinerMessage::UseInvitation { id, request }, None)
        }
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
        (HostMessage::Welcome { founder }, Some(offer)) => Ok((offer, founder, None)),
        (
            HostMessage::Admitted {
                session,
                name,
                founder,
            },
            None,
        ) if !is_own => {
            let human = is_new.then(|| HumanId(hub.key.id()));
            Ok((Offer { session, name }, founder, human))
        }
        (
            HostMessage::AdmittedAs {
                session,
                name,
                founder,
                human,
            },
            None,
        ) if is_own => Ok((Offer { session, name }, founder, Some(human))),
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
        HostMessage::NoInvitation => InvitationError::Gone.into(),
        _ => PairError::Rejected.into(),
    }
}

pub(crate) async fn open(
    peer: &Peer,
) -> Result<(quinn::SendStream, quinn::RecvStream), DaemonError> {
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
