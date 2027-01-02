//! Tasks go from the lead to a worker, a reviewer and back by themselves.
//!
//! - `give`: what somebody does to a task, and the messages that go with it.
//! - `watch`: what time and absence mean for tasks. It notes marks and takes tasks
//!   back.
//! - `around`: who is there, for that.
//! - `tell`: what happened to tasks, for the agents here, and `lead` for the lead.
//! - `led`: that an agent leads now or does not any more, and the notes of leads.
//! - `unmet`: what Plane did not take, for whoever did it.
//! - `tried`: whether a reviewer tried anything.
//! - `turns`: how the last turn of agents ended.
//! - `chosen`: whom somebody chose for a task in Plane.
//! - `flow`: the way of work of each project, for a picture.
//! - `clock`: what only time and the phase of a project tell an agent.
//! - `pace`: when agents write and when they test.
//! - `levels`: how strictly it is checked.
//! - `plan`: goals, the order of tasks, and what the Human has to say first.
//! - `program`: whether the command of the project ended well before a task is finished.
//! - `handover`: what the next worker has to know of the one before.
//! - `propose`: what agents propose that do not lead, and the answers.
//! - `resolve`: from what people type to what the log names.
//!
//! The engine decides what counts, so nothing here has to be right for the state
//! of a task to be the same everywhere.

mod around;
pub(crate) mod chosen;
mod clock;
mod flow;
mod gate;
mod give;
mod handover;
mod lead;
mod led;
mod levels;
mod pace;
mod plan;
mod program;
mod propose;
mod resolve;
mod tell;
mod tried;
pub(crate) mod turns;
mod unmet;
mod watch;

use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, pace_now, set_usual};
use murmur_proto::{
    Facts, Mark, Proposal, RoomSettings, Task, TaskId, TaskInfo, TaskState, TaskWish, Waiting,
};

pub(crate) use self::led::note as note_lead;
pub(crate) use self::{
    around::asking,
    flow::flows,
    gate::gate,
    give::act,
    levels::levels,
    pace::paces,
    plan::plan,
    resolve::agent_ref,
    tell::{News, has_news, news},
    watch::run,
};
use crate::{
    Timing,
    hub::{Active, Hub, lock},
};

/// Part of each room. Everything in here is found out again after a start.
#[derive(Default)]
pub(crate) struct State {
    timing: OnceLock<Timing>,
    /// Plane's list from before the start is there. Until then every task that is
    /// only in Plane seems to be deleted.
    is_loaded: AtomicBool,
    /// What only time and absence show, since that is no entry in the log.
    marks: Mutex<BTreeMap<TaskId, Vec<Mark>>>,
    /// Since when other machines cannot be reached, in Unix milliseconds.
    gone: Mutex<BTreeMap<MachineId, u64>>,
    /// Since when agents are known to be off that do not say since when, as after a
    /// start of their daemon.
    off: Mutex<BTreeMap<(MachineId, Label), u64>>,
    /// Since when this machine is on its network.
    on_net: Mutex<Option<Instant>>,
    /// Since when tasks are in work or in review, as seen from here.
    reached: Mutex<BTreeMap<TaskId, (TaskState, u64)>>,
    /// When each agent here was last woken only for news.
    woken: Mutex<HashMap<String, Instant>>,
}

impl State {
    fn timing(&self) -> Timing {
        self.timing.get().copied().unwrap_or_default()
    }

    fn is_loaded(&self) -> bool {
        self.is_loaded.load(Ordering::Relaxed)
    }

    /// How often to look again if nothing changes.
    pub(crate) fn look(&self) -> Duration {
        self.timing().look
    }

    /// Adds what time shows.
    fn mark(&self, task: &mut Task) {
        let Some(id) = &task.id else { return };
        if let Some(marks) = lock(&self.marks).get(id) {
            // It may have gone on since somebody looked at the clock.
            let still = marks.iter().filter(|mark| {
                matches!(
                    (mark, task.info.state),
                    (Mark::AgentAway, _) | (_, TaskState::Review)
                ) || (task.info.state == TaskState::InWork && **mark != Mark::NeedsFinish)
            });
            task.info.marks.extend(still.cloned());
        }
    }
}

/// What a machine is told that must hear nothing of tasks, see `plane::may_share`.
pub(crate) fn left_out(mut facts: Facts) -> Facts {
    facts.turns.clear();
    facts.chosen.clear();
    facts.used = None;
    facts
}

/// All tasks that are known, as they are shown.
pub(crate) fn all(hub: &Hub, active: &Active) -> Vec<Task> {
    marked(hub, &active.engine)
}

fn marked(hub: &Hub, engine: &Engine) -> Vec<Task> {
    let mut tasks = engine.tasks();
    for task in tasks.iter_mut().filter(|task| task.info.state.is_open()) {
        hub.board.mark(task);
    }
    set_usual(&mut tasks);
    tasks
}

/// Whether a task is of interest without being asked for: it is open, or something
/// that the Human did to it did not happen.
pub(crate) fn is_listed(task: &TaskInfo) -> bool {
    task.state.is_open() || refused(task)
}

/// Whether Plane did not take what the Human did.
fn refused(task: &TaskInfo) -> bool {
    let is_yours = |mark: &Mark| matches!(mark, Mark::Refused { yours: true, .. });
    task.marks.iter().any(is_yours)
}

/// For `Status::tasks`.
pub(crate) fn open(hub: &Hub, active: &Active) -> Vec<TaskInfo> {
    listed(all(hub, active))
}

/// The same, of all that there are.
pub(crate) fn listed(tasks: Vec<Task>) -> Vec<TaskInfo> {
    let tasks = tasks.into_iter().map(|task| task.info);
    tasks.filter(is_listed).collect()
}

/// What agents propose. Only what waits for an answer, unless `all`.
pub(crate) fn proposals(active: &Active, all: bool) -> Vec<Proposal> {
    if !active.engine.has_tasks() {
        return Vec::new();
    }
    let known = active.engine.proposals(all).into_iter();
    known.map(|(_, proposal)| proposal).collect()
}

/// Whether agents work free of all this in the project of a task.
fn is_free(settings: &RoomSettings, task: &TaskInfo) -> bool {
    settings.is_free(&task.project)
}

/// Fills in who writes and who tests now, in each project.
pub(crate) fn fill_paces(settings: &mut RoomSettings, tasks: &[Task]) {
    let paces = std::mem::take(&mut settings.paces).into_iter();
    settings.paces = paces.map(|pace| pace_now(pace, tasks)).collect();
}

/// What only the Human can say about tasks, and since when it waits.
pub(crate) fn waiting(hub: &Hub, active: &Active) -> Vec<(u64, Waiting)> {
    let settings = active.engine.room_settings();
    let wish = |task: TaskInfo| {
        let wish = match task.state {
            _ if refused(&task) => TaskWish::Refused,
            _ if is_free(&settings, &task) => return None,
            _ if task.marks.contains(&Mark::Rewritten) => TaskWish::Allow,
            TaskState::ToDo | TaskState::InWork if task.place.asks_first => TaskWish::Allow,
            TaskState::Review if task.marks.contains(&Mark::NeedsFinish) => TaskWish::Finish,
            TaskState::ToDo if task.marks.contains(&Mark::Foreign) => TaskWish::Allow,
            _ => return None,
        };
        Some((task.since, Waiting::Task { task, wish }))
    };
    open(hub, active).into_iter().filter_map(wish).collect()
}

#[cfg(test)]
mod tests;
