//! The way of work of one project, put together from its tasks for a picture. It
//! only looks, and all of it follows from what the board and the daemon know.

use std::collections::BTreeSet;

use murmur_core::Address;
use murmur_proto::{
    Check, FLOW_DAYS, FLOW_ENOUGH, FlowAgent, FlowRules, FlowStage, FlowTask, ForYou,
    MAX_FLOW_TASKS, Mark, Preset, ProjectFlow, ProjectInfo, REVIEW_ROUNDS, Stage, Stuck, StuckWhy,
    Task, TaskId, TaskPart, TaskState, Trend, Turn, Wanted,
};

use super::state::CLEARER;
use crate::Engine;

/// What a task waits for while nobody but the lead could go on.
pub const LEAD_AWAY: &str = "the lead's machine";

const DAY: u64 = 24 * 60 * 60 * 1000;
const HOUR: u64 = 60 * 60 * 1000;
/// Longer than usual is so many times the usual time, and never less than this.
const LONGER: u64 = 3;
const LEAST: u64 = 2 * HOUR;
/// While nothing is called usual.
const LONG_WORK: u64 = 8 * HOUR;
const LONG_REVIEW: u64 = 4 * HOUR;
/// The next time that it is given back, only the Human can finish it.
const MANY_ROUNDS: u8 = REVIEW_ROUNDS - 1;

/// All about a project that its tasks do not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRoom {
    pub project: ProjectInfo,
    pub rules: FlowRules,
    /// Who has this project. What they do now is filled in here.
    pub people: Vec<FlowAgent>,
    /// Were done and are open again, see `Engine::came_back`.
    pub came_back: BTreeSet<TaskId>,
}

impl Engine {
    /// Tasks that were opened again after they were done, not longer ago than a
    /// flow looks back.
    pub fn came_back(&self, now: u64) -> BTreeSet<TaskId> {
        let views = self.board.views().into_iter();
        let is_recent = |at: u64| at.saturating_add(FLOW_DAYS as u64 * DAY) > now;
        let back = views.filter(|view| view.fold.reopened.is_some_and(is_recent));
        back.map(|view| view.id).collect()
    }
}

/// `tasks` can be of all projects, with the marks that only time shows.
pub fn flow(room: FlowRoom, tasks: &[Task], now: u64) -> ProjectFlow {
    let all = tasks
        .iter()
        .filter(|task| task.info.project == room.project.key);
    let all: Vec<_> = all.collect();
    let is_recent = |at: u64| at.saturating_add(FLOW_DAYS as u64 * DAY) > now;
    let done = all
        .iter()
        .filter(|task| task.info.state == TaskState::Done && is_recent(entered(task)));
    let done: Vec<_> = done.copied().collect();

    let stages = stages(&room, &all, &done);
    let mut people = room.people;
    for one in &mut people {
        let has = |state, agent: fn(&Task) -> &Option<Address>| {
            let its = all.iter().filter(|task| task.info.state == state);
            let its = its.filter(|task| agent(task).as_ref() == Some(&one.agent));
            its.map(|task| task.info.key.clone()).collect()
        };
        one.doing = has(TaskState::InWork, |task| &task.info.worker);
        one.reviewing = has(TaskState::Review, |task| &task.info.reviewer);
    }
    people.sort_by(|a, b| {
        (&a.agent.agent, &a.agent.machine).cmp(&(&b.agent.agent, &b.agent.machine))
    });

    let mut for_you: Vec<_> = all
        .iter()
        .filter_map(|task| {
            Some(ForYou {
                key: task.info.key.clone(),
                what: wanted(task, &room.rules)?,
                since: task.info.since,
            })
        })
        .collect();
    for_you.sort_by(|a, b| (a.since, &a.key).cmp(&(b.since, &b.key)));
    let usual = |stage| usual(&stages, stage);
    // Nobody is held to anything there.
    let watched = all.iter().filter(|_| room.rules.has(Check::Reminders));
    let stuck = watched.filter_map(|task| stuck(task, stage(task, &room.rules)?, usual, now));
    let mut stuck: Vec<_> = stuck.collect();
    stuck.sort_by(|a, b| (a.since, &a.key).cmp(&(b.since, &b.key)));
    let came_back = all.iter().filter(|task| {
        task.id
            .as_ref()
            .is_some_and(|id| room.came_back.contains(id))
    });
    ProjectFlow {
        trend: trend(&done, came_back.count(), now),
        project: room.project.key,
        name: room.project.name,
        rules: room.rules,
        stages,
        people,
        for_you,
        stuck,
    }
}

fn stages(room: &FlowRoom, all: &[&Task], done: &[&Task]) -> Vec<FlowStage> {
    let order = [
        Stage::Later,
        Stage::ToDo,
        Stage::InWork,
        Stage::Review,
        Stage::You,
        Stage::Done,
    ];
    let build = |wanted: Stage| {
        let mut tasks: Vec<_> = match wanted {
            Stage::Done => done.iter().map(|task| shown(task, &room.rules)).collect(),
            _ => all
                .iter()
                .filter(|task| stage(task, &room.rules) == Some(wanted))
                .map(|task| shown(task, &room.rules))
                .collect(),
        };
        tasks.sort_by(|a, b| (a.entered, &a.info.key).cmp(&(b.entered, &b.info.key)));
        if wanted == Stage::Done {
            tasks.reverse();
        }
        // Without a task it is there only if every task goes through it. The same
        // for the reviewers, if every task goes to the Human.
        let is_there = match wanted {
            Stage::You => room.rules.has(Check::YouFinish) || !tasks.is_empty(),
            Stage::Review => {
                let is_checked = room.rules.has(Check::Review) && !room.rules.has(Check::YouFinish);
                is_checked || !tasks.is_empty()
            }
            _ => true,
        };
        let count = tasks.len();
        tasks.truncate(MAX_FLOW_TASKS);
        is_there.then(|| FlowStage {
            stage: wanted,
            count,
            tasks,
            usual_ms: match wanted {
                Stage::InWork => median(
                    done.iter()
                        .filter_map(|task| spent(task, TaskState::InWork)),
                ),
                Stage::Review => median(
                    done.iter()
                        .filter_map(|task| spent(task, TaskState::Review)),
                ),
                _ => None,
            },
        })
    };
    order.into_iter().filter_map(build).collect()
}

/// `None` for one that is cancelled, and so in no stage.
fn stage(task: &Task, rules: &FlowRules) -> Option<Stage> {
    Some(match task.info.state {
        TaskState::Later => Stage::Later,
        TaskState::ToDo => Stage::ToDo,
        TaskState::InWork => Stage::InWork,
        TaskState::Review if is_yours(task, rules) => Stage::You,
        TaskState::Review => Stage::Review,
        TaskState::Done => Stage::Done,
        TaskState::Cancelled => return None,
    })
}

/// Whether nobody but the Human can finish what is in review.
fn is_yours(task: &Task, rules: &FlowRules) -> bool {
    rules.preset != Preset::Off
        && (rules.has(Check::YouFinish)
            || task.rounds >= rules.most_rounds
            || task.info.marks.contains(&Mark::NeedsFinish))
}

fn shown(task: &Task, rules: &FlowRules) -> FlowTask {
    FlowTask {
        info: task.info.clone(),
        entered: entered(task),
        turn: turn(task, rules),
        rounds: task.rounds,
    }
}

/// When it came into the state that it has.
fn entered(task: &Task) -> u64 {
    let same = task.steps.iter().rev();
    let mut same = same.take_while(|step| step.state == task.info.state);
    let last = same.next();
    // A step in the same state is no way into it.
    let first = same.last().or(last);
    first.map_or(task.info.since, |step| step.at)
}

/// What only the Human can do about a task.
fn wanted(task: &Task, rules: &FlowRules) -> Option<Wanted> {
    let has = |mark| task.info.marks.contains(&mark);
    let is_free = rules.preset == Preset::Off;
    let is_refused = |mark: &Mark| matches!(mark, Mark::Refused { yours: true, .. });
    if task.info.marks.iter().any(is_refused) {
        return Some(Wanted::Refused);
    }
    Some(match task.info.state {
        TaskState::Done | TaskState::Cancelled => return None,
        _ if has(Mark::Rewritten) && !is_free => Wanted::Allow,
        TaskState::ToDo if has(Mark::Foreign) && !is_free => Wanted::Allow,
        TaskState::Review if is_yours(task, rules) => Wanted::Finish,
        _ if has(Mark::AsksYou) => Wanted::Answer,
        _ if has(Mark::NeedsYes) => Wanted::Message,
        _ => return None,
    })
}

fn turn(task: &Task, rules: &FlowRules) -> Option<Turn> {
    let info = &task.info;
    if wanted(task, rules).is_some() {
        return Some(Turn::You);
    }
    if matches!(
        info.state,
        TaskState::Later | TaskState::Done | TaskState::Cancelled
    ) {
        return None;
    }
    if matches!(task.id, Some(TaskId::New(_))) {
        return Some(Turn::Plane);
    }
    if let Some(what) = waits(task) {
        let is_leads = what == LEAD_AWAY || what.starts_with(CLEARER);
        return Some(match is_leads {
            true => Turn::Lead,
            false => Turn::Outside,
        });
    }
    let agent = match info.state {
        TaskState::Review => &info.reviewer,
        _ => &info.worker,
    };
    Some(match agent.clone() {
        Some(agent) => Turn::Agent { agent },
        None if rules.preset == Preset::Off => return None,
        None => Turn::Lead,
    })
}

fn waits(task: &Task) -> Option<&str> {
    // What murmur found out comes last, and counts first.
    task.info.marks.iter().rev().find_map(|mark| match mark {
        Mark::Waits { what } => Some(what.as_str()),
        _ => None,
    })
}

fn stuck(
    task: &Task,
    stage: Stage,
    usual: impl Fn(Stage) -> Option<u64>,
    now: u64,
) -> Option<Stuck> {
    let entered = entered(task);
    let is_with_agents = matches!(stage, Stage::InWork | Stage::Review);
    let of_mark = |mark: &Mark| {
        Some(match mark {
            Mark::AgentAway => (0, StuckWhy::Away),
            Mark::Waits { what } if what == LEAD_AWAY => (1, StuckWhy::LeadAway),
            Mark::Error { kind } => (2, StuckWhy::Error { kind: kind.clone() }),
            Mark::Interrupted => (3, StuckWhy::Interrupted),
            Mark::Silent => (4, StuckWhy::Silent),
            Mark::Refused { yours: false, .. } => (5, StuckWhy::Refused),
            Mark::Waits { what } => (6, StuckWhy::Outside { what: what.clone() }),
            _ => return None,
        })
    };
    let marks = task.info.marks.iter().filter_map(of_mark);
    let by_mark = marks.min_by_key(|(rank, _)| *rank);
    if let Some((_, why)) = by_mark.filter(|_| !matches!(stage, Stage::Later | Stage::Done)) {
        return Some(Stuck {
            key: task.info.key.clone(),
            why,
            since: task.info.since,
        });
    }
    if !is_with_agents {
        return None;
    }
    let longest = match (usual(stage), stage) {
        (Some(usual), _) => usual.saturating_mul(LONGER).max(LEAST),
        (None, Stage::Review) => LONG_REVIEW,
        (None, _) => LONG_WORK,
    };
    let why = if task.rounds >= MANY_ROUNDS {
        StuckWhy::Rounds { times: task.rounds }
    } else if entered.saturating_add(longest) < now {
        StuckWhy::Longer
    } else {
        return None;
    };
    Some(Stuck {
        key: task.info.key.clone(),
        why,
        since: entered,
    })
}

fn usual(stages: &[FlowStage], stage: Stage) -> Option<u64> {
    stages.iter().find(|one| one.stage == stage)?.usual_ms
}

/// How long it was in a state, over all rounds. `None` if it never was.
fn spent(task: &Task, state: TaskState) -> Option<u64> {
    let pairs = task.steps.iter().zip(task.steps.iter().skip(1));
    let mut pairs = pairs.filter(|(step, _)| step.state == state).peekable();
    pairs.peek()?;
    Some(
        pairs
            .map(|(step, next)| next.at.saturating_sub(step.at))
            .sum(),
    )
}

/// `None` if there are too few to say so.
fn median(values: impl Iterator<Item = u64>) -> Option<u64> {
    let mut values: Vec<_> = values.collect();
    values.sort_unstable();
    (values.len() >= FLOW_ENOUGH).then(|| values[values.len() / 2])
}

fn trend(done: &[&Task], came_back: usize, now: u64) -> Option<Trend> {
    if done.len() < FLOW_ENOUGH {
        return None;
    }
    let mut days = vec![0; FLOW_DAYS];
    for task in done {
        let ago = now.saturating_sub(entered(task)) / DAY;
        let ago = usize::try_from(ago).unwrap_or(usize::MAX);
        if let Some(day) = FLOW_DAYS
            .checked_sub(ago.saturating_add(1))
            .and_then(|day| days.get_mut(day))
        {
            *day += 1;
        }
    }
    let took = done.iter().filter_map(|task| {
        let mut steps = task.steps.iter();
        let begun = steps.find(|step| step.state == TaskState::InWork)?;
        Some(entered(task).saturating_sub(begun.at))
    });
    let reviewed = done.iter().filter(|task| {
        task.steps
            .iter()
            .any(|step| step.state == TaskState::Review)
    });
    let reviewed: Vec<_> = reviewed.collect();
    let at_once = reviewed.iter().filter(|task| task.rounds == 0).count();
    Some(Trend {
        done: days,
        median_ms: median(took),
        you_ms: median(done.iter().filter_map(|task| waited_for_you(task))),
        first_try_percent: (reviewed.len() >= FLOW_ENOUGH)
            .then(|| u8::try_from(at_once * 100 / reviewed.len()).unwrap_or(100)),
        came_back,
    })
}

/// From the last time that agents had done their part until the Human finished it.
/// `None` if somebody else did, or if it was in Plane.
fn waited_for_you(task: &Task) -> Option<u64> {
    let done = task
        .steps
        .iter()
        .rposition(|step| step.state == TaskState::Done)?;
    let (before, rest) = task.steps.split_at(done);
    let done = rest.first()?;
    let is_human = done.part == TaskPart::Human && done.note.is_empty();
    let last = before
        .last()
        .filter(|last| last.state == TaskState::Review)?;
    is_human.then(|| done.at.saturating_sub(last.at))
}
