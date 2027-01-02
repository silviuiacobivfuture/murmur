//! What is known about the Claudes that are being started here.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Mutex, atomic::AtomicBool},
    time::Duration,
};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{
    EntryId, Failure, LeadGone, NewAgent, RoleFacts, Start, StartInfo, StartRun, StartStep, Starts,
    Tune,
};
use tokio::{sync::Notify, time::Instant};

use super::{asleep, claude, desk::Desk, follow, known, watch, wishes::Wish};
use crate::{
    DaemonError, StartError,
    hub::{lock, now},
    router,
};

/// Starts under way at once.
const MOST: usize = 4;
/// Screens show for this long how a start ended.
const SHOWN: Duration = Duration::from_secs(10 * 60);

/// The Claudes that are being started here. In `Fleet`, since orders from other
/// machines arrive without a `House`. This machine has another ID in each room, so
/// that ID also names the room.
#[derive(Default)]
pub(crate) struct State {
    pub(super) attempts: Mutex<Vec<Attempt>>,
    pub(super) wanted: Mutex<Vec<Wanted>>,
    /// Something above changed, or a Claude may sleep.
    pub(super) look: Notify,
    /// Whether murmur knows how to start a Claude here.
    pub(super) able: Mutex<bool>,
    /// Whether the Human allowed that murmur starts Claudes here, for any room. Kept, since
    /// whoever asks for the router holds the lock of its hub.
    pub(crate) for_router: Mutex<bool>,
    /// See `told`.
    pub(super) told: AtomicBool,
    pub(super) folders: Mutex<BTreeMap<MachineId, Vec<String>>>,
    pub(super) seen: Mutex<BTreeMap<MachineId, watch::Seen>>,
    /// What follows when the lead of a room is gone.
    pub(super) follow: Mutex<BTreeMap<MachineId, follow::Follow>>,
    pub(super) care: Mutex<HashMap<String, asleep::Care>>,
    pub(super) wishes: Mutex<Vec<Wish>>,
    pub(crate) desk: Desk,
}

/// What a start is to bring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum What {
    /// It takes over from the lead that was chosen in `replaces`.
    Lead {
        replaces: Option<EntryId>,
        tune: Tune,
        /// murmur starts it by itself, because the one before cannot lead.
        why: Option<LeadGone>,
    },
    New(Box<NewAgent>),
    /// An agent that is offline, in its old conversation.
    Again {
        claude_session: String,
        name: Label,
    },
    /// A window for one that runs in the background.
    Show {
        claude_session: String,
        name: Label,
    },
}

pub(super) struct Attempt {
    pub(super) id: String,
    pub(super) machine: MachineId,
    pub(super) what: What,
    pub(super) folder: PathBuf,
    /// Whoever shows it is the new one.
    pub(super) key: String,
    pub(super) window: bool,
    /// See `known::Started::marks`.
    pub(super) marks: String,
    pub(super) step: StartStep,
    since: u64,
    /// It joined or failed.
    over: Option<Instant>,
    failure: Option<Failure>,
    hint: Option<Failure>,
    /// For the program in the window, once.
    run: Option<StartRun>,
}

impl Attempt {
    pub(super) fn is_running(&self) -> bool {
        self.over.is_none()
    }

    pub(super) fn is_lead(&self) -> bool {
        matches!(self.what, What::Lead { .. })
    }

    fn end(&mut self, failure: Option<Failure>) {
        self.over = Some(Instant::now());
        self.failure = failure;
        self.run = None;
    }

    /// Nothing more can go wrong with it.
    pub(super) fn joined(&mut self) {
        self.step = StartStep::Joined;
        // Whatever the window asked was answered.
        if self.window {
            self.hint = None;
        }
        self.end(None);
    }

    pub(super) fn note(&mut self, hint: Failure) {
        self.hint = Some(hint);
    }

    fn info(&self) -> StartInfo {
        StartInfo {
            id: self.id.clone(),
            name: match &self.what {
                What::Lead { .. } => None,
                What::New(agent) => agent.name.clone(),
                What::Again { name, .. } | What::Show { name, .. } => Some(name.clone()),
            },
            lead: self.is_lead(),
            window: self.window,
            folder: self.folder.to_string_lossy().into_owned(),
            step: self.step,
            since: self.since,
            failure: self.failure.clone(),
            hint: self.hint.clone(),
            wish: None,
        }
    }
}

/// A start that was ordered in the log, or that follows from something else.
pub(crate) struct Wanted {
    pub(super) machine: MachineId,
    pub(super) folder: Option<String>,
    pub(super) what: What,
    pub(super) window: bool,
}

impl State {
    /// What this machine tells about starting a lead for this room.
    pub(crate) fn describe(&self, engine: &Engine, facts: &mut RoleFacts) {
        // What cannot be read allows nothing.
        let is_open = router::may_start(self, engine).unwrap_or(false);
        facts.start_allowed = is_open && *lock(&self.able);
        facts.asks_permission = facts.start_allowed;
        facts.folders = lock(&self.folders)
            .get(&engine.id())
            .cloned()
            .unwrap_or_default();
        facts.follows = true;
        facts.lead_gone = lock(&self.follow)
            .get(&engine.id())
            .and_then(follow::Follow::seen);
        let attempts = lock(&self.attempts);
        let chosen = engine.last_lead().map(|lead| lead.chosen);
        let mut leads = attempts.iter().rev();
        let last = leads.find(|one| one.is_lead() && one.machine == engine.id());
        facts.start = last.and_then(|one| match (&one.what, &one.failure) {
            _ if one.is_running() => Some(Start::Running(one.since)),
            // Of no interest once somebody else was chosen.
            (What::Lead { replaces, .. }, Some(failure)) if *replaces == chosen => {
                Some(Start::Failed(failure.clone()))
            }
            _ => None,
        });
    }

    /// All starts for one room, and the agents that came from them.
    pub(crate) fn starts(&self, engine: &Engine) -> Starts {
        let mut attempts = lock(&self.attempts);
        attempts.retain(|one| one.is_lead() || one.over.is_none_or(|at| at.elapsed() < SHOWN));
        let here = attempts.iter().filter(|one| {
            one.machine == engine.id() && one.over.is_none_or(|at| at.elapsed() < SHOWN)
        });
        let mut now: Vec<_> = here.map(Attempt::info).collect();
        let wishes = lock(&self.wishes);
        now.extend(wishes.iter().filter_map(|wish| wish.info(engine.id())));
        Starts {
            now,
            agents: known::agents(engine),
            asked_for: Vec::new(),
        }
    }

    /// Whether a lead is starting here, for any room.
    pub(super) fn is_lead_starting(&self) -> bool {
        let attempts = lock(&self.attempts);
        attempts.iter().any(|one| one.is_lead() && one.is_running())
    }

    /// Names that agents of a room will have in a moment.
    pub(super) fn names(&self, machine: MachineId) -> Vec<Label> {
        let attempts = lock(&self.attempts);
        let running = attempts
            .iter()
            .filter(|one| one.machine == machine && one.is_running());
        running
            .filter_map(|one| match &one.what {
                What::New(agent) => agent.name.clone(),
                _ => None,
            })
            .collect()
    }

    /// Begins one, and returns its number. `None` if the same is under way.
    pub(super) fn claim(
        &self,
        wanted: Wanted,
        folder: &Path,
    ) -> Result<Option<String>, DaemonError> {
        let (id, key) = (claude::letters::<4>()?, claude::letters::<16>()?);
        let mut attempts = lock(&self.attempts);
        let is_lead = |one: &Attempt| one.is_lead();
        let is_same = |one: &&Attempt| match &wanted.what {
            What::Lead { .. } => is_lead(one),
            What::New(_) => false,
            What::Again { claude_session, .. } | What::Show { claude_session, .. } => {
                matches!(&one.what,
                    What::Again { claude_session: other, .. }
                    | What::Show { claude_session: other, .. } if other == claude_session)
            }
        };
        if attempts
            .iter()
            .filter(|one| one.is_running())
            .any(|one| is_same(&one))
        {
            return Ok(None);
        }
        if attempts.iter().filter(|one| one.is_running()).count() >= MOST {
            return Err(StartError::Limit.into());
        }
        if matches!(wanted.what, What::Lead { .. }) {
            attempts.retain(|one| !one.is_lead());
        }
        attempts.push(Attempt {
            id: id.clone(),
            machine: wanted.machine,
            what: wanted.what,
            folder: folder.to_owned(),
            key,
            window: wanted.window,
            step: StartStep::Asked,
            since: now(),
            over: None,
            failure: None,
            hint: None,
            marks: String::new(),
            run: None,
        });
        Ok(Some(id))
    }

    /// Does something with a start that is under way. `None` if it is over.
    pub(super) fn with<T>(&self, id: &str, act: impl FnOnce(&mut Attempt) -> T) -> Option<T> {
        let mut attempts = lock(&self.attempts);
        let one = attempts
            .iter_mut()
            .find(|one| one.id == id && one.is_running());
        one.map(act)
    }

    /// Only forward. What is told later can be about something earlier.
    pub(super) fn step(&self, id: &str, step: StartStep) {
        self.with(id, |one| one.step = one.step.max(step));
    }

    pub(super) fn has_joined(&self, id: &str) -> bool {
        let attempts = lock(&self.attempts);
        let mut all = attempts.iter();
        all.any(|one| one.id == id && one.step == StartStep::Joined)
    }

    /// Ends a start, unless the new one has joined.
    pub(super) fn fail(&self, id: &str, failure: Failure) -> bool {
        self.with(id, |one| one.end(Some(failure))).is_some()
    }

    pub(super) fn offer(&self, id: &str, run: Option<StartRun>) {
        self.with(id, |one| one.run = run);
    }

    /// For the program in the window.
    pub(super) fn take(&self, id: &str) -> Result<StartRun, StartError> {
        let run = self.with(id, |one| one.run.take()).flatten();
        run.ok_or(StartError::Over)
    }

    /// The start whose key this is, if it is still under way.
    pub(super) fn with_key(&self, key: &str) -> Option<(String, MachineId)> {
        let attempts = lock(&self.attempts);
        let is_it = |one: &&Attempt| one.is_running() && !key.is_empty() && one.key == key;
        let found = attempts.iter().find(is_it);
        found.map(|one| (one.id.clone(), one.machine))
    }

    /// Why no lead was started, unless one is on its way.
    pub(super) fn refuse(&self, machine: MachineId, replaces: Option<EntryId>, why: Failure) {
        let mut attempts = lock(&self.attempts);
        if attempts.iter().any(|one| one.is_lead() && one.is_running()) {
            return;
        }
        attempts.retain(|one| !one.is_lead());
        let what = What::Lead {
            replaces,
            tune: Tune::default(),
            why: None,
        };
        attempts.push(Attempt {
            id: String::new(),
            machine,
            what,
            folder: PathBuf::new(),
            key: String::new(),
            window: false,
            step: StartStep::Asked,
            since: now(),
            over: Some(Instant::now()),
            failure: Some(why),
            hint: None,
            marks: String::new(),
            run: None,
        });
    }
}
