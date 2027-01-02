//! When agents write and when they test. The rule and the phase are settings of the room,
//! and a task says itself whether it is written. So all machines come to the same answer
//! of whose turn it is.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use murmur_core::Address;
use murmur_proto::{
    AgentRef, CheckRun, Held, MAX_CHECK_RUNS, MAX_EXPECT_MILLIS, MAX_PROGRAM, Mark, Priority,
    ProjectPace, Refused, Task, TaskAct, TaskPlace, TaskState, TaskTime, WorkPhase, day_end,
    day_of, is_commit,
};

use super::view::View;
use crate::Engine;

/// What a task says about its time and its tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Paced {
    pub(super) due: Option<u64>,
    pub(super) expect: Option<u64>,
    /// The day on which the work began, or should begin.
    pub(super) start: Option<u64>,
    pub(super) priority: Priority,
    /// Since when it is written and not tested, and the commit.
    pub(super) written: Option<(u64, Option<String>)>,
    /// The latest last. Names of agents can change, so they are not in the runs.
    pub(super) ran: Vec<(CheckRun, Option<AgentRef>)>,
}

/// 0 takes it away.
fn or_none(value: u64) -> Option<u64> {
    (value > 0).then_some(value)
}

impl Paced {
    /// As `TaskInfo::turn`.
    pub(super) fn turn(&self) -> (Reverse<Priority>, u64) {
        (Reverse(self.priority), self.due.unwrap_or(u64::MAX))
    }

    pub(super) fn is_written(&self) -> bool {
        self.written.is_some()
    }

    /// What Plane says. The Human can change all of it there. An estimate is only a size,
    /// so a time that fits into it stays as somebody said it.
    pub(super) fn meet(&mut self, place: &TaskPlace) {
        self.due = place.time.due;
        self.start = place.time.start;
        self.priority = place.priority;
        if let Some(size) = &place.time.estimate
            && !self.expect.is_some_and(|expect| size.fits(expect))
        {
            self.expect = Some(size.expect);
        }
    }

    /// For a task that is opened again.
    pub(super) fn again(&mut self) -> Self {
        Self {
            written: None,
            ..std::mem::take(self)
        }
    }

    pub(super) fn take(&mut self, act: &TaskAct, at: u64, by: Option<&AgentRef>) {
        match act {
            TaskAct::Written { commit, .. } => self.written = Some((at, commit.clone())),
            TaskAct::Begin { .. } => {
                self.written = None;
                let today = day_end(&day_of(at));
                // Work that begins sooner than it should begins today.
                if self.start.is_none_or(|start| Some(start) > today) {
                    self.start = today;
                }
            }
            TaskAct::Finish { .. }
            | TaskAct::GiveBack { .. }
            | TaskAct::Stop { .. }
            | TaskAct::Accept { .. }
            | TaskAct::Cancel { .. } => self.written = None,
            TaskAct::Ran {
                command,
                commit,
                passed,
                seen,
                ..
            } => {
                let run = CheckRun {
                    command: command.trim().into(),
                    commit: commit.trim().into(),
                    passed: *passed,
                    at,
                    by: None,
                    seen: *seen,
                };
                self.ran.push((run, by.cloned()));
                let old = self.ran.len().saturating_sub(MAX_CHECK_RUNS);
                self.ran.drain(..old);
            }
            TaskAct::Time { due, expect, .. } => {
                self.due = due.map_or(self.due, or_none);
                self.expect = expect.map_or(self.expect, or_none);
            }
            TaskAct::Priority { priority, .. } => self.priority = *priority,
            _ => {}
        }
    }
}

/// Whether others can rely on what an act says about time and checks.
pub(super) fn check_paced(act: &TaskAct) -> Result<(), Refused> {
    let form = |what: &str| Err(Refused::TaskForm(what.into()));
    match act {
        TaskAct::Written {
            commit: Some(commit),
            ..
        }
        | TaskAct::Ran { commit, .. }
            if !is_commit(commit.trim()) =>
        {
            form("the commit has to be the hash that git shows, with 7 characters or more")
        }
        TaskAct::Ran { command, .. }
            if command.trim().is_empty()
                || command.chars().count() > MAX_PROGRAM
                || command.contains(char::is_control) =>
        {
            form("the command has to be one line, and not a long one")
        }
        TaskAct::Time {
            expect: Some(expect),
            ..
        } if *expect > MAX_EXPECT_MILLIS => form("the expected time is longer than 60 days"),
        TaskAct::Time {
            due: None,
            expect: None,
            ..
        } => form("it says no day and no expected time"),
        _ => Ok(()),
    }
}

/// Whether nobody can go on with a task for a reason that tests do not change. Such a
/// task holds no others back.
fn is_stuck(task: &Task) -> bool {
    let marks = task.info.marks.iter();
    task.info.place.asks_first
        || marks
            .filter(|mark| !matches!(mark, Mark::Refused { .. } | Mark::Foreign))
            .count()
            > 0
}

/// Fills in who writes and who tests. `tasks` can be of all projects, with the marks that
/// only time shows.
pub fn pace_now(mut pace: ProjectPace, tasks: &[Task]) -> ProjectPace {
    let its = tasks.iter().filter(|task| {
        task.info.project == pace.project && !task.info.place.goal && task.info.state.is_open()
    });
    let its: Vec<_> = its.collect();
    let in_work = its
        .iter()
        .filter(|task| task.info.state == TaskState::InWork);
    let (written, writing): (Vec<&Task>, Vec<&Task>) =
        in_work.partition(|task| task.info.place.time.written.is_some());
    let writers = writing.iter().filter(|task| !is_stuck(task));
    let writers: BTreeMap<_, _> = writers
        .filter_map(|task| task.info.worker.as_ref())
        .map(|agent| (agent.to_string(), agent.clone()))
        .collect();
    pace.writing = writers.into_values().collect();
    let since = |task: &Task| {
        let written = task.info.place.time.written;
        (written.unwrap_or(task.info.since), task.info.key.clone())
    };
    let mut written = written;
    written.sort_by_key(|task| since(task));
    pace.written = written.iter().map(|task| task.info.key.clone()).collect();
    pace.turns = match pace.phase {
        WorkPhase::Write => Vec::new(),
        WorkPhase::Test => turns(&pace, &its, since),
    };
    pace
}

/// Who tests now. A review comes first, since it is nearly done. Whoever tests goes on
/// until the task changes its state, as nobody gets in before them.
fn turns<K: Ord>(pace: &ProjectPace, its: &[&Task], since: impl Fn(&Task) -> K) -> Vec<Address> {
    let mut all: Vec<_> = its
        .iter()
        .filter(|task| !is_stuck(task))
        .filter_map(|task| match task.info.state {
            TaskState::Review => Some((0, since(task), task.info.reviewer.as_ref()?)),
            TaskState::InWork => Some((1, since(task), task.info.worker.as_ref()?)),
            _ => None,
        })
        .collect();
    all.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let mut turns: Vec<Address> = Vec::new();
    for (.., agent) in all {
        if turns.len() < usize::from(pace.rule.testers) && !turns.contains(agent) {
            turns.push(agent.clone());
        }
    }
    turns
}

/// The phase to which murmur goes by itself now. `pace` is filled in by `pace_now`.
pub fn next_phase(pace: &ProjectPace, tasks: &[Task]) -> Option<WorkPhase> {
    if !pace.rule.on || !pace.rule.auto {
        return None;
    }
    let its = tasks
        .iter()
        .filter(|task| task.info.project == pace.project && !task.info.place.goal);
    let mut ready = its.filter(|task| !is_stuck(task));
    match pace.phase {
        WorkPhase::Write => {
            // The Human said "Write" after all of these were written, so that counts.
            let is_new = |task: &Task| {
                let written = task.info.place.time.written;
                task.info.state == TaskState::InWork && written.is_some_and(|at| at > pace.since)
            };
            (pace.writing.is_empty() && ready.any(is_new)).then_some(WorkPhase::Test)
        }
        WorkPhase::Test => {
            let is_left =
                |task: &Task| matches!(task.info.state, TaskState::InWork | TaskState::Review);
            (!ready.any(is_left)).then_some(WorkPhase::Write)
        }
    }
}

impl Engine {
    /// The rule and the phase of each project in which murmur checks anything.
    pub(crate) fn paces(&self) -> Vec<ProjectPace> {
        let state = self.room_state();
        if !state.tasks {
            return Vec::new();
        }
        let checked = self.projects().into_iter();
        let checked = checked.filter(|project| !state.rules_for(&project.id).is_off());
        let pace = |project: murmur_proto::ProjectRef| {
            let held = state.pace_of(&project.id);
            ProjectPace {
                project: project.key,
                phase: held.phase,
                rule: held.rule,
                since: held.since,
                by_murmur: held.by_murmur,
                ..ProjectPace::default()
            }
        };
        let mut paces: Vec<_> = checked.map(pace).collect();
        paces.sort_by(|a, b| a.project.cmp(&b.project));
        paces
    }

    /// How many agents write in the project of a task, without that one.
    fn writers(&self, view: &View<'_>, all: &[View<'_>]) -> usize {
        let writes = all.iter().filter(|other| {
            other.id != view.id
                && other.project() == view.project()
                && other.state == TaskState::InWork
                && !other.fold.plan.is_goal
                && !other.fold.paced.is_written()
                && other.fold.waits.is_none()
        });
        let who: BTreeSet<_> = writes.filter_map(|one| one.fold.worker.as_ref()).collect();
        who.len()
    }

    /// Whether nobody may test there now, since many write. A review can wait then.
    pub(super) fn is_quiet(&self, view: &View<'_>, all: &[View<'_>]) -> bool {
        let Some(project) = view.project() else {
            return false;
        };
        let pace = self.room_state().pace_of(project);
        pace.rule.on
            && pace.phase == WorkPhase::Write
            && self.writers(view, all) > usize::from(pace.rule.quiet_above)
    }

    /// Why no agent begins this task now.
    pub(super) fn pace_holds(&self, view: &View<'_>, all: &[View<'_>]) -> Option<Held> {
        if view.state != TaskState::ToDo {
            return None;
        }
        let pace = self.room_state().pace_of(view.project()?);
        if !pace.rule.on {
            return None;
        }
        if pace.phase == WorkPhase::Test {
            let key = self.project_for(view).map(|project| project.key);
            return Some(Held::TestPhase(key.unwrap_or_default()));
        }
        let writers = self.writers(view, all);
        (writers >= usize::from(pace.rule.writers)).then_some(Held::ManyWrite(writers))
    }

    pub(super) fn time_of(&self, view: &View<'_>) -> TaskTime {
        let paced = &view.fold.paced;
        let is_goal = view.fold.plan.is_goal;
        let (spent, now) = match is_goal {
            // Its time is that of its tasks.
            true => Default::default(),
            false => view.fold.spent(),
        };
        let written = paced
            .written
            .as_ref()
            .filter(|_| view.state == TaskState::InWork);
        let runs = paced.ran.iter().map(|(run, by)| CheckRun {
            by: by.as_ref().and_then(|agent| self.address_of(agent)),
            ..run.clone()
        });
        TaskTime {
            due: paced.due,
            start: paced.start,
            expect: paced.expect,
            estimate: view
                .plane
                .and_then(|task| task.info.place.time.estimate.clone()),
            usual: None,
            written: written.map(|(at, _)| *at),
            commit: written.and_then(|(_, commit)| commit.clone()),
            spent,
            now,
            checks: runs.collect(),
        }
    }
}
