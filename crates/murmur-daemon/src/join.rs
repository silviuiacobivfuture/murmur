//! Creates and joins rooms.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use murmur_core::{Label, MachineId, Named, VersionVector, check_name};
use murmur_engine::EngineError;
use murmur_net::{NetError, Peer};
use murmur_pair::{Context, Joiner, PairError, Verifier};
use murmur_proto::{FoundRoom, HostMessage, HumanId, Invitation, JoinerMessage, Secret};
use tokio::{
    sync::watch,
    task::block_in_place,
    time::{Instant, sleep, timeout, timeout_at},
};

use crate::{
    DaemonError, InvitationError,
    defaults::Protection,
    find,
    guard::blocking,
    hold::is_lasting,
    host::{UNSEEN, hear, say},
    hub::{Hub, Net, lock, now},
    human::keep_password,
    nets,
    profile::{Enrolment, random},
    shared::{self, PASSWORD, PIN},
};

pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const PAIR_TIMEOUT: Duration = Duration::from_secs(20);
/// The other machine gives up sooner, for example while either is very busy, and
/// a machine that it let in already gets the same answer again.
const TRIES: u32 = 2;
const PAUSE: Duration = Duration::from_secs(1);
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
    protection: Protection,
) -> Result<(), DaemonError> {
    check_name(Named::Machine, machine.as_str()).map_err(EngineError::from)?;
    let _entering = hub.entering.lock().await;
    if hub.is_in_room() {
        return Err(DaemonError::AlreadyInRoom);
    }
    // Without one, as with an old client, the room belongs to no net.
    let on = nets::refresh(hub).await;
    let enrolment = Enrolment {
        room: random()?,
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
                engine.move_room(&name, now())
            })?;
        }
        hub.with(|active| keep_password(&active.engine, Some(&protection.password)))?;
        shared::change_here(hub, PASSWORD, protection.password)?;
        match protection.pin {
            Some(pin) => shared::change_here(hub, PIN, Some(pin)),
            None => Ok(()),
        }
    })
}

/// Makes a room the current one. It is stored last, so that an interrupted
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
        net.serve(Some(&enrolment.room));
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

/// Returns the verifier of the new one.
pub(crate) async fn change_password(hub: &Hub, password: Secret) -> Result<Vec<u8>, DaemonError> {
    let verifier = stretch(password).await?;
    shared::change_here(hub, PASSWORD, verifier.clone())?;
    Ok(verifier)
}

/// Which room to join, and where. Without a room, the one offered there.
pub(crate) struct Destination {
    pub(crate) through: SocketAddr,
    pub(crate) room: Option<[u8; 16]>,
}

/// How a joiner shows that it may.
#[derive(Clone)]
enum With {
    /// The room is known, unless the other machine did not offer it.
    Password(Option<Offer>, Secret),
    /// With what checks the password, if it is into a room of this very Human.
    Invitation(Invitation, Option<Vec<u8>>),
}

/// `known` are the rooms that this machine is in already.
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
            let wanted = offers.find(|offer| match &to.room {
                Some(id) => offer.id == *id,
                None => !known.contains(&offer.id),
            });
            let offer = wanted.ok_or(match to.room {
                Some(_) => DaemonError::NotOffered,
                None => DaemonError::AlreadyInRoom,
            })?;
            Some(Offer::from(offer))
        }
        // It does not count this machine as its user's own. The Human named it
        // directly, so the password alone decides.
        Err(DaemonError::NotOffered) => None,
        Err(error) => return Err(error),
    };
    let room = offered.as_ref().map(|offer| offer.room);
    let with = With::Password(offered, password);
    come_in(hub, net, (through, room), machine, with, known).await
}

/// Joins the room of another Human, or one that this one was invited to.
pub(crate) async fn accept(
    hub: &Arc<Hub>,
    net: &Net,
    (invitation, brought): (Invitation, Option<Vec<u8>>),
    machine: Label,
    known: Vec<[u8; 16]>,
) -> Result<(), DaemonError> {
    let at = (invitation.through, Some(invitation.room));
    let with = With::Invitation(invitation, brought);
    come_in(hub, net, at, machine, with, known).await
}

async fn come_in(
    hub: &Arc<Hub>,
    net: &Net,
    (through, room): (SocketAddr, Option<[u8; 16]>),
    machine: Label,
    with: With,
    known: Vec<[u8; 16]>,
) -> Result<(), DaemonError> {
    check_name(Named::Machine, machine.as_str()).map_err(EngineError::from)?;
    let entering = hub.entering.lock().await;
    if hub.is_in_room() || room.is_some_and(|id| known.contains(&id)) {
        return Err(DaemonError::AlreadyInRoom);
    }
    let at = (through, room.as_ref());
    let knock = || knock(hub, net, at, with.clone(), machine.clone());
    let (introducer, (offer, founder, human)) = persist(knock).await?;
    // It may only now be known which one it is.
    if known.contains(&offer.room) {
        return Err(DaemonError::AlreadyInRoom);
    }
    // The room took it, so this machine can compare with it later.
    let proven = match with {
        With::Password(_, password) => Some(stretch(password).await?),
        With::Invitation(_, brought) => brought,
    };
    let enrolment = Enrolment {
        room: offer.room,
        name: offer.name,
        founder,
        introducer: Some(introducer),
        storage_key: random()?,
    };
    // Before it hears anything, so that it is this Human's or not in it at all.
    enter(hub, net, &enrolment, || {
        hub.with(|active| keep_password(&active.engine, proven.as_ref()))?;
        match human {
            Some(human) => hub.update(|engine| engine.declare(human, now())),
            None => Ok(()),
        }
    })?;
    drop(entering);
    hub.found(introducer, through);
    hub.look.notify_one();
    arrival(hub.changes.subscribe(), || first_sync(hub, introducer)).await
}

/// Tries once more if the connection breaks.
async fn persist<T, F>(mut knock: impl FnMut() -> F) -> Result<T, DaemonError>
where
    F: Future<Output = Result<T, DaemonError>>,
{
    for _ in 1..TRIES {
        match knock().await {
            Err(DaemonError::Net(NetError::Lost(_))) => sleep(PAUSE).await,
            answered => return answered,
        }
    }
    match knock().await {
        // Nothing connects again by itself before this machine is in.
        Err(DaemonError::Net(NetError::Lost(_))) => Err(NetError::Unreachable.into()),
        answered => answered,
    }
}

/// The room, its founder, and for an invitation whose machine this becomes.
type Proved = (Offer, MachineId, Option<HumanId>);

/// One connection to the machine that lets others in, and who that is.
async fn knock(
    hub: &Hub,
    net: &Net,
    (through, room): (SocketAddr, Option<&[u8; 16]>),
    with: With,
    machine: Label,
) -> Result<(MachineId, Proved), DaemonError> {
    let connected = timeout(PAIR_TIMEOUT, net.connect_to_pair(through, room)).await;
    let peer = connected.map_err(|_| NetError::Unreachable)??;
    let proved = timeout(PAIR_TIMEOUT, prove(hub, &peer, with, machine)).await;
    peer.connection.close(0_u32.into(), b"");
    Ok((peer.id, proved.map_err(|_| NetError::Unreachable)??))
}

/// How far the first exchange with the room has come.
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

/// The room a machine offers.
#[derive(Clone)]
struct Offer {
    room: [u8; 16],
    name: Label,
}

impl From<FoundRoom> for Offer {
    fn from(found: FoundRoom) -> Self {
        Self {
            room: found.id,
            name: found.name,
        }
    }
}

/// Proves that the Human knows the password or has an invitation. Learns the founder,
/// and for an invitation whose machine this becomes. It also proves that the other
/// machine is in a room with this password, so what it says of it can be believed.
async fn prove(hub: &Hub, peer: &Peer, with: With, name: Label) -> Result<Proved, DaemonError> {
    let (mut send, mut receive) = open(peer).await?;
    let (password, is_own, is_brought) = match &with {
        With::Password(_, password) => (password.clone(), false, false),
        With::Invitation(invitation, brought) => {
            (invitation.password(), invitation.is_own, brought.is_some())
        }
    };
    let (joiner, request) = Joiner::start(&password.0)?;
    let is_new = matches!(&with, With::Invitation(..)) && !is_own;
    let (start, offered) = match with {
        With::Password(Some(offer), _) => (JoinerMessage::Join { request }, Some(offer)),
        With::Password(None, _) => (JoinerMessage::JoinUnseen { request }, None),
        With::Invitation(Invitation { id, .. }, _) => {
            (JoinerMessage::UseInvitation { id, request }, None)
        }
    };
    say(&mut send, &start).await?;
    let response = match hear(&mut receive).await? {
        HostMessage::Challenge { response } => response,
        other => return Err(refusal(&other)),
    };
    let context = Context {
        room: offered.as_ref().map_or(UNSEEN, |offer| offer.room),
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
                room,
                name,
                founder,
            },
            None,
        ) if !is_own || is_brought => {
            let human = is_new.then(|| HumanId(hub.key.id()));
            Ok((Offer { room, name }, founder, human))
        }
        (
            HostMessage::AdmittedAs {
                room,
                name,
                founder,
                human,
            },
            None,
        ) if is_own => Ok((Offer { room, name }, founder, Some(human))),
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
mod tests;
