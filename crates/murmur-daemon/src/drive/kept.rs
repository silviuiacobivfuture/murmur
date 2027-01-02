//! What was chosen for each agent here and which commands the Human ran in it. Kept by
//! Claude session, so that nothing of it can reach another conversation.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentCommand, CommandRun, DriveOrder, Failure, KEPT_RUNS, LiveParts, PlanWindow, RunState,
    Tune, Tuned, Tunes,
};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use super::Who;
use crate::{
    DaemonError, DriveError,
    hub::{lock, now},
};

const SETTING: &str = "drive";

/// Of one Claude session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Kept {
    pub(super) tunes: Tunes,
    /// It was set by a new start, so each next one has to get it as well.
    pub(super) by_restart: bool,
    pub(super) runs: Vec<CommandRun>,
    /// The order for a new conversation that is on its way, and whether the Claude began
    /// with it. Only that one can take the agent along.
    pub(super) fresh: Option<(String, bool)>,
}

impl Kept {
    pub(super) fn add(&mut self, run: CommandRun) {
        self.runs.push(run);
        let over = self.runs.len().saturating_sub(KEPT_RUNS);
        self.runs.drain(..over);
    }

    pub(super) fn end(&mut self, id: &str, state: RunState) {
        if let Some(run) = self.runs.iter_mut().find(|run| run.id == id) {
            run.state = state;
        }
    }

    /// Without the plugin in the Claude nobody can say any more how an open one went, for
    /// example after the daemon started again.
    pub(super) fn seen(&self, is_listening: bool) -> Vec<CommandRun> {
        let mut kept = self.clone();
        if !is_listening {
            kept.lose();
        }
        kept.runs
    }

    /// Returns whether any was open. A later word about one still counts.
    pub(super) fn lose(&mut self) -> bool {
        let mut any = false;
        // One that began is on disk, so its end counts also after murmur started again.
        self.fresh.take_if(|(_, begun)| !*begun);
        for run in &mut self.runs {
            if run.state.is_open() {
                any = true;
                run.state = failed(&DriveError::Lost(run.command.clone()).into());
            }
        }
        any
    }
}

pub(super) fn failed(error: &DaemonError) -> RunState {
    RunState::Failed {
        failure: Failure::from(error),
        at: now(),
    }
}

pub(super) fn begun(id: &str, command: &str, words: &str, who: Who<'_>) -> CommandRun {
    CommandRun {
        id: id.to_owned(),
        command: command.to_owned(),
        words: words.to_owned(),
        at: now(),
        by: match who {
            Who::Human => None,
            Who::Guest(name) => name.cloned(),
        },
        state: RunState::Waits,
    }
}

type All = BTreeMap<String, Kept>;

/// What cannot be read is gone. Only a choice is lost with it, and it can be made again.
fn load(engine: &Engine) -> Result<All, DaemonError> {
    let stored = engine.setting(SETTING)?;
    let all = stored.and_then(|json| serde_json::from_slice(&json).ok());
    Ok(all.unwrap_or_default())
}

pub(super) fn of(engine: &Engine, session: &str) -> Result<Kept, DaemonError> {
    Ok(load(engine)?.remove(session).unwrap_or_default())
}

/// Nothing is written if `change` fails or leaves all as it was.
pub(super) fn change<T>(
    engine: &Engine,
    session: &str,
    change: impl FnOnce(&mut Kept) -> Result<T, DaemonError>,
) -> Result<T, DaemonError> {
    let mut all = load(engine)?;
    let before = all.clone();
    let done = change(all.entry(session.to_owned()).or_default())?;
    all.retain(|session, kept| {
        *kept != Kept::default() && !engine.agents_where(|id| id == session).is_empty()
    });
    if all != before {
        let json = serde_json::to_vec(&all).map_err(|_| EngineError::Internal)?;
        engine.set_setting(SETTING, &json)?;
    }
    Ok(done)
}

/// The same agent in another Claude session.
pub(super) fn carry(
    engine: &Engine,
    from: &str,
    to: &str,
    change_it: impl FnOnce(&mut Kept),
) -> Result<(), DaemonError> {
    let moved = load(engine)?.remove(from).unwrap_or_default();
    change(engine, to, |kept| {
        *kept = moved;
        change_it(kept);
        Ok(())
    })
}

/// What a new start of this Claude has to get on its command line.
pub(crate) fn flags(engine: &Engine, session: &str) -> Tune {
    let kept = of(engine, session).unwrap_or_default();
    match kept.by_restart {
        true => kept.tunes.agent,
        false => Tune::default(),
    }
}

/// For `Facts`: what each agent here uses.
pub(crate) fn tuned(state: &State, engine: &Engine) -> BTreeMap<murmur_core::Label, Tuned> {
    let kept = load(engine).unwrap_or_default();
    let known = lock(&state.known);
    let sessions = kept.keys().chain(known.keys());
    let of = |session: &String| {
        let name = engine.agents_where(|id| id == session).pop()?;
        let chosen = kept.get(session).map(|kept| kept.tunes.agent.clone());
        let known = known.get(session).cloned().unwrap_or_default();
        let tuned = Tuned {
            tune: chosen.unwrap_or_default().or(&known.own),
            subagents: known.subagents,
            mark: known.mark,
        };
        Some((name, tuned))
    };
    sessions.filter_map(of).collect()
}

/// What a Claude said about itself since the daemon started.
#[derive(Debug, Clone, Default)]
pub(super) struct Known {
    pub(super) own: Tune,
    pub(super) commands: Vec<AgentCommand>,
    pub(super) subagents: BTreeMap<String, Tune>,
    pub(super) plan: Vec<PlanWindow>,
    pub(super) parts: Option<LiveParts>,
    mark: u64,
}

struct Listener {
    number: u64,
    orders: mpsc::UnboundedSender<DriveOrder>,
}

/// The Claudes that can be reached. In `Fleet`, by Claude session, which is an agent in one
/// room only.
#[derive(Default)]
pub(crate) struct State {
    listeners: Mutex<HashMap<String, Listener>>,
    known: Mutex<HashMap<String, Known>>,
    count: Mutex<u64>,
}

impl State {
    fn next(&self) -> u64 {
        let mut count = lock(&self.count);
        // Another daemon may have counted before, and screens compare the numbers.
        *count = (*count + 1).max(now());
        *count
    }

    pub(super) fn is_listening(&self, session: &str) -> bool {
        let all = lock(&self.listeners);
        all.get(session).is_some_and(|one| !one.orders.is_closed())
    }

    /// A newer one takes the place of the one before.
    pub(super) fn begin(&self, session: &str) -> (u64, mpsc::UnboundedReceiver<DriveOrder>) {
        let (orders, received) = mpsc::unbounded_channel();
        let number = self.next();
        lock(&self.listeners).insert(session.to_owned(), Listener { number, orders });
        (number, received)
    }

    /// Returns whether it was still the present one.
    pub(super) fn end(&self, session: &str, number: u64) -> bool {
        let mut all = lock(&self.listeners);
        let is_it = all.get(session).is_some_and(|one| one.number == number);
        if is_it {
            all.remove(session);
        }
        is_it
    }

    pub(super) fn send(&self, session: &str, order: DriveOrder) -> bool {
        let all = lock(&self.listeners);
        all.get(session)
            .is_some_and(|one| one.orders.send(order).is_ok())
    }

    pub(super) fn known(&self, session: &str) -> Known {
        lock(&self.known).get(session).cloned().unwrap_or_default()
    }

    /// How much of the plan is used, as the module of this Claude said it last.
    pub(crate) fn plan(&self, session: &str) -> Vec<PlanWindow> {
        let known = lock(&self.known);
        known
            .get(session)
            .map(|known| known.plan.clone())
            .unwrap_or_default()
    }

    pub(super) fn learn(&self, session: &str, learn: impl FnOnce(&mut Known)) {
        let mark = self.next();
        let mut all = lock(&self.known);
        let known = all.entry(session.to_owned()).or_default();
        learn(known);
        known.mark = mark;
    }

    /// The listener of before ends. The module connects again with the new session.
    pub(super) fn carry(&self, from: &str, to: &str) {
        lock(&self.listeners).remove(from);
        let known = lock(&self.known).remove(from);
        self.learn(to, |now| *now = known.unwrap_or_default());
    }

    /// Screens look again.
    pub(super) fn touch(&self, session: &str) {
        self.learn(session, |_| ());
    }
}
