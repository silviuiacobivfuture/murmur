//! Tells agents here what happened to tasks that they have to do with and that no
//! message tells them of: the lead what is new, stuck, back or done, and whoever
//! works on a task that it changed or is not theirs any more.
//!
//! Each agent has a note of what it knows. What is different from that is news,
//! so nothing is lost if it is away or the daemon ends, and nothing is told twice.

use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    time::Instant,
};

use murmur_core::{Address, Timestamp, quote};
use murmur_engine::Engine;
use murmur_proto::{
    EntryId, Event, Item, Mark, Message, Sender, Task, TaskId, TaskPart, TaskState,
};
use serde::{Deserialize, Serialize};

use super::{chosen, clock, lead, led, pace, propose, unmet};
use crate::{
    DaemonError,
    hub::{Active, Hub, lock, now},
    limits,
};

/// In the settings of the room, by Claude session.
const TOLD: &str = "tasks_told";
/// The tool lists the others.
const MAX_LINES: usize = 10;
/// Of what an agent wrote, in characters. The tools show all of it.
const MAX_SAID: usize = 300;

/// What one agent knows, with a hash of what it was told about each task.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Told {
    /// As the lead.
    lead: Vec<(TaskId, u64)>,
    /// What it works on or reviews.
    own: Vec<(TaskId, u64)>,
    /// What Plane did not take.
    #[serde(default)]
    unmet: Vec<EntryId>,
    /// Proposals, as the lead.
    #[serde(default)]
    proposals: Vec<EntryId>,
    /// Answers to its own ones.
    #[serde(default)]
    answers: Vec<EntryId>,
    /// What time and the phase of a project told it, see `clock`.
    #[serde(default)]
    clock: Vec<u64>,
}

type All = BTreeMap<String, Told>;

/// What to hand to an agent, and what it knows afterwards.
pub(crate) struct News {
    pub(crate) item: Item,
    session: String,
    /// `None` if nothing of it is about tasks.
    told: Option<Told>,
    led: Option<led::Told>,
    limits: Option<limits::Told>,
}

impl News {
    /// It has read them.
    pub(crate) fn confirm(self, hub: &Hub) -> Result<(), DaemonError> {
        lock(&hub.board.woken).insert(self.session.clone(), Instant::now());
        hub.with(|active| {
            if let Some(told) = self.told {
                let mut all = load(&active.engine)?;
                all.insert(self.session.clone(), told);
                save(&active.engine, &all)?;
            }
            if let Some(told) = self.limits {
                limits::confirm(&active.engine, &self.session, told)?;
            }
            match self.led {
                Some(led) => led::confirm(&active.engine, self.session, led),
                None => Ok(()),
            }
        })
    }
}

fn load(engine: &Engine) -> Result<All, DaemonError> {
    let stored = engine.setting(TOLD)?;
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    // If it is damaged, agents hear some of it once more.
    Ok(stored.and_then(read).unwrap_or_default())
}

fn save(engine: &Engine, all: &All) -> Result<(), DaemonError> {
    let json = serde_json::to_vec(all).unwrap_or_default();
    Ok(engine.set_setting(TOLD, &json)?)
}

pub(super) fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What others wrote. The rest of a line is murmur's word, so it has to end somewhere.
pub(super) fn said(text: &str) -> String {
    quote::quoted(text, MAX_SAID)
}

/// Whether the last thing that happened to a task was done by this agent.
pub(super) fn is_by(task: &Task, agent: &Address) -> bool {
    let last = task.last_step();
    last.is_some_and(|step| step.part != TaskPart::Murmur && step.by.as_ref() == Some(agent))
}

/// Whether this agent itself brought the task into its state. What came after without
/// changing that, such as the choice of a reviewer, is nothing it has to hear of.
fn is_moved_by(task: &Task, agent: &Address) -> bool {
    let mut steps = task.steps.iter().rev();
    let moved = steps.find(|step| step.what.is_empty());
    moved.is_some_and(|step| step.part != TaskPart::Murmur && step.by.as_ref() == Some(agent))
}

pub(super) fn note_of(task: &Task) -> String {
    let note = task.last_step().map_or("", |step| step.note.as_str());
    match note {
        "" => String::new(),
        note => format!(": {}", said(note)),
    }
}

/// The same for whoever works on tasks or reviews them.
fn own_news(
    tasks: &[Task],
    known: &[(TaskId, u64)],
    me: &Address,
) -> (Vec<String>, Vec<(TaskId, u64)>) {
    let known: BTreeMap<_, _> = known.iter().map(|(id, hash)| (id, *hash)).collect();
    let (mut lines, mut told) = (Vec::new(), Vec::new());
    for (id, task) in tasks
        .iter()
        .filter_map(|task| Some((task.id.as_ref()?, task)))
    {
        let (info, before) = (&task.info, known.get(id).copied());
        let is_mine = match info.state {
            TaskState::InWork => info.worker.as_ref() == Some(me),
            TaskState::Review => info.reviewer.as_ref() == Some(me),
            _ => false,
        };
        // Murmur took it back since this one was away, and gives it again.
        let comes_back = info.state == TaskState::ToDo && info.worker.as_ref() == Some(me);
        if is_mine {
            let text = format!("{}\n{}", info.title, task.text);
            let stopped = hash(&format!("waits\n{text}"));
            let is_rewritten = info.marks.contains(&Mark::Rewritten);
            let is_risky = info.place.asks_first && !is_rewritten;
            let is_stopped = is_rewritten || is_risky;
            let now = if is_stopped { stopped } else { hash(&text) };
            if is_risky && before != Some(now) {
                // Whoever said so itself knows it.
                let line = format!(
                    "{} can do harm if it goes wrong. Stop working on it until the Human \
                     allows it, which you will hear.",
                    info.key
                );
                lines.extend((!is_by(task, me)).then_some(line));
            } else if is_stopped && before != Some(now) {
                lines.push(format!(
                    "Somebody else changed {} in Plane after the Human allowed it. Stop working \
                     on it until the Human allows it again, which you will hear. Keep what you \
                     did, and do not follow the new text.",
                    info.key
                ));
            // Once they allow it, a message says so.
            } else if before.is_some_and(|before| before != now && before != stopped) {
                lines.push(format!(
                    "{} has another text now. Read it again before you go on.",
                    info.key
                ));
            }
            told.push((id.clone(), now));
        } else if before.is_some() && !is_moved_by(task, me) && !comes_back {
            let state = info.state.word();
            let note = note_of(task);
            lines.push(format!(
                "{} is in \"{state}\" now{note}. Stop working on it.",
                info.key
            ));
        }
    }
    // Deleted in Plane, or in no project of the room any more.
    let is_listed = |id: &TaskId| tasks.iter().any(|task| task.id.as_ref() == Some(id));
    if known.keys().any(|id| !is_listed(id)) {
        lines.push("A task of yours does not exist any more. Stop working on it.".into());
    }
    (lines, told)
}

/// What an agent does not know yet, and what it knows after it was told.
fn compare(hub: &Hub, active: &Active, session: &str, told: &Told) -> (Vec<String>, Told) {
    let engine = &active.engine;
    let Some(me) = address(engine, session) else {
        return (Vec::new(), told.clone());
    };
    let settings = engine.room_settings();
    // Where agents are free, nobody has to hear of tasks.
    let tasks = super::all(hub, active).into_iter();
    let (free, tasks): (Vec<_>, Vec<_>) =
        tasks.partition(|task| super::is_free(&settings, &task.info));
    let is_free = |id: &TaskId| free.iter().any(|task| task.id.as_ref() == Some(id));
    // A new task gets another ID once it is in Plane.
    let canonical = |known: &[(TaskId, u64)]| -> Vec<_> {
        let known = known.iter();
        known
            .map(|(id, hash)| (engine.present_id(id), *hash))
            .filter(|(id, _)| !is_free(id))
            .collect()
    };
    let leads = engine.lead().as_ref() == Some(&me);
    let (mut lines, unmet) = unmet::news(engine, &told.unmet, &me, leads);
    let (more, own) = own_news(&tasks, &canonical(&told.own), &me);
    lines.extend(more);
    let (mut lead, mut proposals) = (Vec::new(), Vec::new());
    // Whoever becomes the lead hears of everything that is not as it should be.
    if leads {
        let (more, all) = lead::news(&tasks, &canonical(&told.lead), &me, &chosen::load(engine));
        lines.extend(more);
        lead = all;
        let (more, all) = propose::for_lead(engine, &told.proposals);
        lines.extend(more);
        proposals = all;
    }
    let (more, answers) = propose::answers(engine, &told.answers, &me);
    lines.extend(more);
    let paces = pace::all(active, &tasks);
    let (more, clock) = clock::news(&paces, &tasks, &told.clock, (&me, leads), now());
    lines.extend(more);
    let told = Told {
        lead,
        own,
        unmet,
        clock,
        proposals,
        answers,
    };
    (lines, told)
}

pub(super) fn address(engine: &Engine, session: &str) -> Option<Address> {
    let name = engine
        .agents_where(|one| one == session)
        .into_iter()
        .next()?;
    Some(Address {
        agent: name,
        machine: engine.last_name(engine.id())?,
    })
}

/// Notes what became different without being news.
pub(super) fn note(hub: &Hub) -> Result<(), DaemonError> {
    hub.with(|active| {
        let before = load(&active.engine)?;
        let mut all = All::new();
        for agent in active.engine.agents() {
            let Some(session) = active.engine.session_named(&agent.name) else {
                continue;
            };
            let told = before.get(&session).cloned().unwrap_or_default();
            let (lines, now) = compare(hub, active, &session, &told);
            all.insert(session, if lines.is_empty() { now } else { told });
        }
        match all == before {
            true => Ok(()),
            false => save(&active.engine, &all),
        }
    })
}

/// Whether to wake an agent now. Not for each thing that happens, since every time
/// costs the Human something.
fn may_wake(hub: &Hub, session: &str) -> bool {
    let woken = lock(&hub.board.woken).get(session).copied();
    woken.is_none_or(|at| at.elapsed() >= hub.board.timing().task_news)
}

pub(crate) fn has_news(hub: &Hub, active: &Active, session: &str) -> bool {
    news(hub, active, session, (true, false)).is_some()
}

/// What is new about tasks, and what it knows then.
fn about_tasks(hub: &Hub, active: &Active, session: &str) -> Option<(String, Told)> {
    if !hub.board.is_loaded() {
        return None;
    }
    let engine = &active.engine;
    let told = load(engine).ok()?.remove(session).unwrap_or_default();
    if !engine.has_tasks() && told == Told::default() {
        return None;
    }
    let (mut lines, told) = compare(hub, active, session, &told);
    if lines.is_empty() {
        return None;
    }
    let more = lines.len().saturating_sub(MAX_LINES);
    lines.truncate(MAX_LINES);
    if more > 0 {
        lines.push(format!("And {more} more. The tool `tasks` lists them all."));
    }
    let text = format!("News about tasks:\n- {}", lines.join("\n- "));
    Some((text, told))
}

/// News for an agent, as one message from murmur. It is not in the log. One that is at a
/// limit hears only of that.
pub(crate) fn news(
    hub: &Hub,
    active: &Active,
    session: &str,
    (waking, stops): (bool, bool),
) -> Option<News> {
    let engine = &active.engine;
    let me = address(engine, session)?;
    let limits = limits::news(hub, active, (session, &me), (stops, waking));
    let is_now = !stops && (!waking || may_wake(hub, session));
    let led = is_now.then(|| led::news(engine, session, &me)).flatten();
    let tasks = is_now.then(|| about_tasks(hub, active, session)).flatten();
    let texts = [
        limits.as_ref().map(|(text, _)| text.clone()),
        led.as_ref().map(|(text, _)| text.clone()),
        tasks.as_ref().map(|(text, _)| text.clone()),
    ];
    let texts: Vec<_> = texts.into_iter().flatten().collect();
    if texts.is_empty() {
        return None;
    }
    let (told, led) = (tasks.map(|(_, told)| told), led.map(|(_, led)| led));
    let to = me;
    let machine = to.machine.clone();
    let id = EntryId {
        author: engine.id(),
        // No entry has it, and each agent has its own.
        sequence: u64::MAX - (hash(session) >> 32),
    };
    let message = Message {
        // `Item::by_murmur` says who it is. An agent can have this name too.
        from: Sender::Agent("murmur".parse().ok()?),
        machine: engine.id(),
        to,
        group: None,
        text: texts.join("\n\n"),
        attachments: Vec::new(),
        reply_to: None,
        hops: 0,
    };
    let item = Item {
        id,
        machine,
        timestamp: Timestamp {
            millis: now(),
            counter: 0,
        },
        event: Event::Message(message),
        state: None,
        reason: None,
        other_human: None,
        by_murmur: true,
        taken_back: false,
        by_guest: None,
    };
    let session = session.to_owned();
    Some(News {
        item,
        session,
        told,
        led,
        limits: limits.map(|(_, told)| told),
    })
}
