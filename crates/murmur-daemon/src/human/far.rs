//! Shows another machine of this Human that they are behind a request, and checks it
//! where another one asks.
//!
//! The exchange is the one of `murmur-pair` for joining. It is bound to the room, both
//! machines, their connection and the bytes of the request. So the machine that is
//! asked learns neither the PIN nor the password, and what it hears is of no use for
//! anything else.

use std::time::Duration;

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_net::{NetError, Peer};
use murmur_pair::{Asking, Joiner, PairError, Verifier};
use murmur_proto::{
    Area, HELP_SECONDS, Knows, Opening, PeerAnswer, PeerAsk, PeerAsked, PeerSshReply, ProofProblem,
    ProofStep, Secret, StartAsk, StartFolders, WORK_PROTOCOL,
};
use quinn::{RecvStream, SendStream};
use tokio::time::timeout;

use super::{Proven, Shown, mark, own_name, password, proven_for, yes};
use crate::{
    DaemonError, StartError, clients,
    contexts::help,
    control, fleet,
    guard::{self, blocking},
    host::{hear, say},
    hub::{Hub, is_removed, lock},
    link, own, ssh, start, versions,
};

/// The other machine may have to ask Claude Code for its login.
const PATIENCE: Duration = Duration::from_secs(60);
/// How long the proof may take after it began.
const STALLED: Duration = Duration::from_secs(20);

/// How long an answer may take to arrive before this machine does what ends the way.
const TOLD: Duration = Duration::from_secs(2);

/// A secret, and which one it is.
pub(crate) type Typed = (Knows, Secret);

/// Why there is no answer.
pub(crate) enum Unheard {
    Away,
    Other(DaemonError),
}

impl<E: Into<DaemonError>> From<E> for Unheard {
    fn from(error: E) -> Self {
        Self::Other(error.into())
    }
}

/// The same bytes on both sides. A proof with one secret is none with another one.
fn request(knows: Knows, ask: &str) -> [u8; 32] {
    let kind = match knows {
        Knows::Pin => 0,
        Knows::PinBefore => 1,
        Knows::Password => 2,
    };
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[kind]);
    hasher.update(ask.as_bytes());
    *hasher.finalize().as_bytes()
}

/// Asks `machine`, and proves `typed` to it if it wants to know.
pub(crate) async fn ask(
    hub: &Hub,
    machine: MachineId,
    asked: &PeerAsked,
    typed: Option<Typed>,
) -> Result<PeerAnswer, Unheard> {
    versions::require_same(hub, machine)?;
    let peer = lock(&hub.links).get(&machine).map(|link| link.peer.clone());
    let peer = peer.ok_or(Unheard::Away)?;
    let protocol = link::protocol(hub, &peer).await;
    if protocol.map_err(|_| Unheard::Away)? < WORK_PROTOCOL {
        return Err(NetError::Incompatible.into());
    }
    let ask = serde_json::to_string(asked).map_err(|_| EngineError::Internal)?;
    let patience = match asked {
        PeerAsked::Help(_) => PATIENCE + Duration::from_secs(HELP_SECONDS),
        _ => PATIENCE,
    };
    let answer = timeout(patience, exchange(hub, &peer, ask, typed)).await;
    let answer = match answer {
        Ok(Ok(answer)) => answer,
        Ok(Err(DaemonError::Net(_))) | Err(_) => return Err(Unheard::Away),
        Ok(Err(error)) => return Err(Unheard::Other(error)),
    };
    let answer = serde_json::from_str(&answer).map_err(|_| NetError::Incompatible)?;
    match answer {
        PeerAnswer::Unproven(problem) => Err(problem.into()),
        PeerAnswer::Ssh(PeerSshReply::Failed(problem)) => Err(problem.into()),
        PeerAnswer::Failed(failure) => Err(murmur_client::ClientError::Refused(failure).into()),
        answer => Ok(answer),
    }
}

async fn exchange(
    hub: &Hub,
    peer: &Peer,
    ask: String,
    typed: Option<Typed>,
) -> Result<String, DaemonError> {
    let (joiner, proof) = match typed {
        Some((knows, secret)) => {
            let (joiner, first) = Joiner::start(&secret.0)?;
            let context = Asking {
                room: hub.room_id().ok_or(DaemonError::NoRoom)?,
                asker: hub.key.id(),
                asked: peer.id,
                channel: peer.channel_binding()?,
                request: request(knows, &ask),
            };
            (Some((joiner, context, knows)), Some((knows, first)))
        }
        None => (None, None),
    };
    let opened = peer.connection.open_bi().await;
    let (mut send, mut receive) = opened.map_err(NetError::from)?;
    say(&mut send, &PeerAsk::Proven(Opening { ask, proof })).await?;
    let response = match hear(&mut receive).await? {
        ProofStep::Answer(answer) => return Ok(answer),
        ProofStep::Prove(response) => response,
    };
    let Some((joiner, asking, knows)) = joiner else {
        return Err(NetError::Incompatible.into());
    };
    // What is wrong shows here first. The other machine counted it already.
    let last = blocking(move || joiner.finish(&response, &asking)).await;
    let (_, last) = last.map_err(|error| match error {
        DaemonError::Pair(PairError::Rejected) => {
            let name = hub.machine_name(peer.id);
            wrong(
                knows,
                name.map_or_else(String::new, |name| name.to_string()),
            )
            .into()
        }
        error => error,
    })?;
    say(&mut send, &last).await?;
    // `send` ends when this returns. That tells the other machine that its answer was
    // read, so that it can do what ends the connection.
    match hear(&mut receive).await? {
        ProofStep::Answer(answer) => Ok(answer),
        ProofStep::Prove(_) => Err(NetError::Incompatible.into()),
    }
}

fn wrong(knows: Knows, machine: String) -> ProofProblem {
    match knows {
        Knows::Pin | Knows::PinBefore => ProofProblem::WrongPin,
        Knows::Password => ProofProblem::WrongPassword(machine),
    }
}

/// The Human's yes for another machine. `pin` is the one of the room, which this
/// machine has checked. The password or the old PIN is needed only for some.
pub(crate) async fn allow_there(
    hub: &Hub,
    machine: MachineId,
    area: Area,
    (pin, before, password): (Secret, Option<Secret>, Option<Secret>),
    (port, folders): (Option<u16>, Option<StartFolders>),
) -> Result<(), Unheard> {
    let asked = PeerAsked::Allow {
        area,
        pin: Some(mark(hub, pin.clone()).await?),
        port,
        folders,
    };
    let given = |secret: Option<Secret>| secret.filter(|secret| !secret.0.is_empty());
    let typed = match (given(password), given(before)) {
        (Some(password), _) => (Knows::Password, password),
        (None, Some(before)) => (Knows::PinBefore, before),
        (None, None) => (Knows::Pin, pin),
    };
    ask(hub, machine, &asked, Some(typed)).await.map(|_| ())
}

/// Ends the yes for another machine. That needs no proof.
pub(crate) async fn forbid_there(hub: &Hub, machine: MachineId, area: Area) -> Result<(), Unheard> {
    let asked = PeerAsked::Allow {
        area,
        pin: None,
        port: None,
        folders: None,
    };
    ask(hub, machine, &asked, None).await.map(|_| ())
}

/// Answers another machine.
pub(crate) async fn answer(
    hub: &std::sync::Arc<Hub>,
    peer: &Peer,
    opening: Opening,
    (send, receive): (&mut SendStream, &mut RecvStream),
) -> Result<(), DaemonError> {
    let mut next = None;
    let answer = async {
        let asked = serde_json::from_str::<PeerAsked>(&opening.ask);
        let asked = asked.map_err(|_| NetError::Incompatible)?;
        may_ask(hub, peer, &asked)?;
        let proven = match &opening.proof {
            // Others would learn here if a guess was right, and could use up all of them.
            Some(proof) if !is_for_others(&asked) => {
                prove(hub, peer, &opening.ask, &asked, proof, (send, receive)).await?
            }
            _ => Proven::default(),
        };
        // It may have been removed while it proved something.
        may_ask(hub, peer, &asked)?;
        carry_out(hub, peer, asked, proven, &mut next).await
    };
    let answer = answer.await.unwrap_or_else(|error| match error {
        DaemonError::Proof(problem) => PeerAnswer::Unproven(problem),
        DaemonError::Ssh(problem) => PeerAnswer::Ssh(PeerSshReply::Failed(problem)),
        error => PeerAnswer::Failed(error.failure()),
    });
    let answer = serde_json::to_string(&answer).map_err(|_| EngineError::Internal)?;
    let told = say(send, &ProofStep::Answer(answer)).await;
    let _ = send.finish();
    if let (Some((room, after)), Some(house)) = (next, hub.fleet.house()) {
        // It may end this very connection, and with it an answer that was not read yet.
        let _ = timeout(TOLD, receive.read(&mut [0; 1])).await;
        clients::carry_on(&house, &room, after);
    }
    told
}

/// All that machines of other Humans can ask for. It needs no proof, and `guests` looks
/// for itself at what they were given.
fn is_for_others(asked: &PeerAsked) -> bool {
    matches!(
        asked,
        PeerAsked::Start(StartAsk::Wish { .. }) | PeerAsked::Guest(_)
    )
}

/// Whoever asks from outside learns nothing else.
fn may_ask(hub: &Hub, peer: &Peer, asked: &PeerAsked) -> Result<(), DaemonError> {
    versions::require_same(hub, peer.id)?;
    hub.with(|active| {
        let engine = &active.engine;
        if !engine.is_member(peer.id) || is_removed(engine) {
            return Err(DaemonError::Removed);
        }
        if engine.is_same_human(peer.id) || is_for_others(asked) {
            return Ok(());
        }
        let name = engine.last_name(engine.id()).ok_or(EngineError::Internal)?;
        Err(StartError::NotYours(name).into())
    })
}

/// Checks a proof. It proves nothing if there is nothing here to check it with, and
/// then what it was for says why.
async fn prove(
    hub: &Hub,
    peer: &Peer,
    ask: &str,
    asked: &PeerAsked,
    (knows, first): &(Knows, Vec<u8>),
    (send, receive): (&mut SendStream, &mut RecvStream),
) -> Result<Proven, DaemonError> {
    let area = match asked {
        PeerAsked::Ssh(_) => Area::Ssh,
        PeerAsked::Control(_) => Area::Control,
        PeerAsked::Allow { area, .. } => *area,
        PeerAsked::Start(_)
        | PeerAsked::Help(_)
        | PeerAsked::Lead { .. }
        | PeerAsked::Wake { .. }
        | PeerAsked::Guest(_)
        | PeerAsked::Own(_) => Area::Starts,
    };
    let verifier = match knows {
        Knows::Password => proven_for(hub)?,
        knows => hub.with(|active| yes::verifier(&active.engine, area, *knows))?,
    };
    let Some(verifier) = verifier else {
        return Ok(Proven::default());
    };
    // Before the answer, since that already tells whoever asks if they were right.
    let counter = password::counter(*knows, area);
    // There is one password for all rooms, and so one counter for it.
    let count = |action: &dyn Fn(&Hub) -> Result<(), DaemonError>| match knows {
        Knows::Password => own::where_kept(hub, action),
        Knows::Pin | Knows::PinBefore => action(hub),
    };
    count(&|kept| guard::attempt(kept, counter)).map_err(|error| match error {
        DaemonError::Pair(PairError::Throttled { retry_after_secs }) => {
            ProofProblem::Wait(retry_after_secs).into()
        }
        error => error,
    })?;
    let context = Asking {
        room: hub.room_id().ok_or(DaemonError::NoRoom)?,
        asker: peer.id,
        asked: hub.key.id(),
        channel: peer.channel_binding()?,
        request: request(*knows, ask),
    };
    let (pending, response) = Verifier::from_bytes(&verifier)?.respond(first, &context)?;
    say(send, &ProofStep::Prove(response)).await?;
    let last = timeout(STALLED, hear::<Vec<u8>>(receive)).await;
    let last = last.map_err(|_| NetError::Unreachable)??;
    if pending.finish(&last).is_err() {
        return Err(wrong(*knows, own_name(hub)).into());
    }
    count(&|kept| guard::keep(kept, counter, &murmur_pair::Attempts::default()))?;
    Ok(Proven(Some(*knows)))
}

async fn carry_out(
    hub: &std::sync::Arc<Hub>,
    peer: &Peer,
    asked: PeerAsked,
    proven: Proven,
    next: &mut control::Next,
) -> Result<PeerAnswer, DaemonError> {
    let shown = Shown::Far(proven);
    let house = super::house(hub)?;
    match asked {
        PeerAsked::Start(ask) => {
            let reply = start::answer(&house, hub, peer.id, ask, shown).await?;
            return Ok(PeerAnswer::Start(reply));
        }
        PeerAsked::Ssh(ask) => {
            let reply = ssh::carry_out(hub, peer, ask, shown).await?;
            return Ok(PeerAnswer::Ssh(reply));
        }
        PeerAsked::Control(ask) => {
            let (reply, then) = control::answer(&house, hub, peer.id, ask, &shown).await?;
            *next = then;
            return Ok(PeerAnswer::Control(reply));
        }
        PeerAsked::Help(help) => {
            // It starts a Claude too, so it needs the same.
            super::decides(hub, Area::Starts, &shown).await?;
            super::require(hub, Area::Starts)?;
            return tokio::select! {
                text = help::for_peer(hub, &help) => Ok(PeerAnswer::Help(text?)),
                // Nobody is left to wait for it.
                _ = peer.connection.closed() => Err(NetError::Unreachable.into()),
            };
        }
        PeerAsked::Lead { folder, replaces } => {
            start::ordered(hub, folder, replaces, shown).await?
        }
        PeerAsked::Wake { agent } => wake(hub, &agent, shown).await?,
        PeerAsked::Allow {
            area, pin: None, ..
        } => match area {
            Area::Starts => start::forbid(&house)?,
            Area::Ssh => ssh::forbid(&house)?,
            Area::Control => super::forbid(&house, area)?,
        },
        PeerAsked::Allow {
            area,
            pin,
            port,
            folders,
        } => match area {
            Area::Starts => start::allow(&house, hub, shown, pin, folders).await?,
            Area::Ssh => ssh::allow(&house, hub, shown, pin, port).await?,
            Area::Control => super::allow(&house, hub, area, shown, pin).await?,
        },
        PeerAsked::Guest(ask) => {
            return super::guests::answer(&house, hub, peer, ask)
                .await
                .map(PeerAnswer::Guest);
        }
        PeerAsked::Own(ask) => {
            let answer = own::answer(hub, peer, ask, proven).await?;
            return Ok(PeerAnswer::Own(answer));
        }
    }
    Ok(PeerAnswer::Done)
}

/// For callers with a name for a machine that is away.
impl Unheard {
    pub(crate) fn or_away(self, away: impl Into<DaemonError>) -> DaemonError {
        match self {
            Self::Away => away.into(),
            Self::Other(error) => error,
        }
    }
}

/// Wakes one that ended here.
async fn wake(hub: &Hub, agent: &Label, shown: Shown<'_>) -> Result<(), DaemonError> {
    super::decides(hub, Area::Starts, &shown).await?;
    super::require(hub, Area::Starts)?;
    if let Some(ended) = fleet::restart_here(hub, agent) {
        start::wake(hub, ended);
    }
    Ok(())
}
