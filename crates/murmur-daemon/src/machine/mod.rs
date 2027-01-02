//! What this machine tells its Human about itself: what it is, how busy it is, and
//! what fills its disks. Only machines of the same Human get an answer.
//!
//! A look each minute keeps a short history, in memory only. More is measured only
//! while somebody asks again and again, and it ends by itself when they stop.

mod measure;
mod warn;

use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use murmur_core::MachineId;
use murmur_engine::EngineError;
use murmur_machine::{Problem, Scans, specs};
use murmur_net::{NetError, Peer};
use murmur_proto::{
    DiskAsk, DiskScan, Failure, Known, LIVE_WAIT_MILLIS, Live, MachineAsk, MachineReply,
    MachineTopic, Missing, PeerWork, PeerWorkReply, Point, Reply, Warning, WorkAnswer, WorkRefusal,
};
use tokio::{
    sync::{Notify, watch},
    task::block_in_place,
    time::{Instant, sleep, timeout},
};

pub(crate) use self::{
    measure::run,
    warn::{heard, notices},
};
use crate::{
    DaemonError, MachineError,
    hub::{Hub, lock, now},
    work::{
        self,
        remote::{Silence, exchange},
    },
};

/// Somebody who watches asks again within this time.
const WATCHED: Duration = Duration::from_secs(8);
/// The first sample takes a moment, also on a machine that is very busy.
const FIRST: Duration = Duration::from_secs(8);
const LOOK: Duration = Duration::from_millis(250);

/// In `Fleet`, since other machines ask without a `House`.
pub(crate) struct State {
    watched: Mutex<Option<Instant>>,
    wake: Notify,
    live: watch::Sender<Option<Arc<Live>>>,
    history: Mutex<VecDeque<Point>>,
    scans: Scans,
    warnings: warn::State,
    /// Warnings of other machines that were told here, since they come through each
    /// room, and again with each connection.
    told: Mutex<HashSet<(String, u64)>>,
    /// Where murmur keeps its own data.
    folder: OnceLock<PathBuf>,
}

impl State {
    /// How busy the processor was in the last minute, in tenths of a percent.
    pub(crate) fn load(&self) -> Option<u16> {
        lock(&self.history).back().map(|point| point.cpu)
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            watched: Mutex::default(),
            wake: Notify::new(),
            live: watch::Sender::new(None),
            history: Mutex::default(),
            scans: Scans::default(),
            warnings: warn::State::default(),
            told: Mutex::default(),
            folder: OnceLock::new(),
        }
    }
}

impl State {
    pub(crate) fn warnings(&self) -> Vec<Warning> {
        self.warnings.now()
    }

    fn is_watched(&self) -> bool {
        lock(&self.watched).is_some_and(|until| Instant::now() < until)
    }

    /// The next sample after the one that the client has.
    async fn live(&self, after: u64, wait: Duration) -> Result<Live, MachineError> {
        *lock(&self.watched) = Some(Instant::now() + wait + WATCHED);
        self.wake.notify_one();
        let mut live = self.live.subscribe();
        // There is none while nobody watches. Then the first one is worth waiting for.
        let wait = match live.borrow().is_some() {
            true => wait,
            false => wait.max(FIRST),
        };
        // The numbers began again if the daemon did, so a smaller one is new too.
        let is_next =
            |live: &Option<Arc<Live>>| live.as_ref().is_some_and(|live| live.number != after);
        let _ = timeout(wait, live.wait_for(is_next)).await;
        let newest = self.live.borrow().clone();
        newest
            .map(|live| (*live).clone())
            .ok_or(MachineError::Silent)
    }

    async fn disk(&self, ask: DiskAsk) -> Result<DiskScan, MachineError> {
        let mut end = Instant::now();
        let (place, under, levels) = match ask {
            DiskAsk::Scan { place } => {
                let own = self.folder.get().cloned().into_iter().collect();
                block_in_place(|| self.scans.start(place.as_deref(), own, now))?;
                (None, Vec::new(), 1)
            }
            DiskAsk::Stop => {
                self.scans.stop();
                (None, Vec::new(), 1)
            }
            DiskAsk::Show {
                place,
                under,
                levels,
                wait_ms,
            } => {
                end += Duration::from_millis(wait_ms.min(LIVE_WAIT_MILLIS).into());
                (place, under, levels)
            }
        };
        while self.scans.is_running() && Instant::now() < end {
            sleep(LOOK).await;
        }
        Ok(self.scans.show(place.as_deref(), &under, levels)?)
    }

    async fn about(&self, topic: MachineTopic) -> Result<MachineReply, DaemonError> {
        Ok(match topic {
            MachineTopic::Specs => MachineReply::Specs(block_in_place(specs)),
            MachineTopic::Live { after, wait_ms } => {
                let wait = Duration::from_millis(wait_ms.min(LIVE_WAIT_MILLIS).into());
                MachineReply::Live(self.live(after, wait).await?)
            }
            MachineTopic::History => {
                MachineReply::History(lock(&self.history).iter().cloned().collect())
            }
            MachineTopic::Disk(ask) => MachineReply::Disk(self.disk(ask).await?),
            MachineTopic::Warnings => self.warnings.show(),
            MachineTopic::SetWarnings(limits) => {
                self.warnings.set(limits)?;
                self.warnings.show()
            }
        })
    }
}

impl From<Problem> for MachineError {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Running => Self::ScanRuns,
            Problem::NoFolder => Self::NoFolder,
            Problem::NotHere => Self::NotHere,
            Problem::NoResult => Self::NoResult,
        }
    }
}

/// Answers a client, about this machine or another one of its Human.
pub(crate) async fn reply(hub: &Hub, ask: MachineAsk) -> Result<Reply, DaemonError> {
    let MachineAsk { machine, about } = ask;
    let Some(name) = machine else {
        return Ok(Reply::Machine(hub.fleet.gauges.about(about).await?));
    };
    let id = hub.with(|active| {
        let engine = &active.engine;
        let all = engine.machines();
        let found = all.into_iter().find(|(_, known)| *known == name);
        let (id, _) = found.ok_or_else(|| EngineError::UnknownMachine(name.clone()))?;
        match engine.is_same_human(id) {
            true => Ok::<_, DaemonError>(id),
            false => Err(MachineError::NotYours(name.clone()).into()),
        }
    })?;
    if id == hub.key.id() {
        return Ok(Reply::Machine(hub.fleet.gauges.about(about).await?));
    }
    let answer = exchange(hub, id, &PeerWork::Machine(about)).await;
    let answer = answer.map_err(|silence| match silence {
        Silence::Away => MachineError::Away(name.clone()).into(),
        Silence::Outdated => MachineError::Outdated(name.clone()).into(),
        Silence::Other(error) => error,
    })?;
    let reply = match answer {
        WorkAnswer::Given(reply) => serde_json::from_str(&reply).ok(),
        WorkAnswer::Refused(WorkRefusal::Busy) => return Err(MachineError::Busy.into()),
        // It says so if it does not know this question, or is not ours any more.
        WorkAnswer::Refused(_) => return Err(MachineError::Outdated(name).into()),
    };
    match reply {
        Some(PeerWorkReply::Machine(reply)) => Ok(match *reply {
            MachineReply::Failed(failure) => Reply::Failed(failure),
            reply => Reply::Machine(reply),
        }),
        _ => Err(NetError::Incompatible.into()),
    }
}

/// Answers another machine, which `work::answer` found to be of the same Human.
pub(crate) async fn answer(hub: &Hub, peer: &Peer, topic: MachineTopic) -> WorkAnswer {
    let gauges = &hub.fleet.gauges;
    let Some(_place) = hub.fleet.work.waiting(peer.id) else {
        return WorkAnswer::Refused(WorkRefusal::Busy);
    };
    let has_pin = work::may_ask(hub, peer.id).is_ok();
    let about = async {
        if matches!(topic, MachineTopic::Disk(_)) && !has_pin {
            return Err(MachineError::PinNeeded.into());
        }
        gauges.about(topic).await
    };
    let found: Result<_, DaemonError> = tokio::select! {
        found = about => found,
        // Nobody is left to wait for it.
        _ = peer.connection.closed() => return WorkAnswer::Refused(WorkRefusal::Unknown),
    };
    // It may have been removed in this very moment.
    if !is_ours(hub, peer.id) {
        return WorkAnswer::Refused(WorkRefusal::Unknown);
    }
    let reply = match found {
        Ok(MachineReply::Live(live)) if !has_pin => MachineReply::Live(Live {
            processes: Known::Missing(Missing::NeedsPin),
            ..live
        }),
        Ok(reply) => reply,
        Err(error) => MachineReply::Failed(Failure::from(&error)),
    };
    match serde_json::to_string(&PeerWorkReply::Machine(Box::new(reply))) {
        Ok(json) => WorkAnswer::Given(json),
        Err(_) => WorkAnswer::Refused(WorkRefusal::Unknown),
    }
}

fn is_ours(hub: &Hub, machine: MachineId) -> bool {
    work::may_ask(hub, machine) != Err(WorkRefusal::Unknown)
}
