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

use murmur_core::{Address, Label, Timestamp, quote};
use murmur_engine::Engine;
use murmur_proto::{
    ChosenAgent, EntryId, Event, Item, Mark, Message, Sender, Task, TaskId, TaskPart, TaskState,
};
use serde::{Deserialize, Serialize};

use super::{chosen, unmet};
use crate::{
    DaemonError,
    hub::{Active, Hub, lock, now},
};

/// In the settings of the room, by Claude session.
const TOLD: &str = "tasks_told";
/// The tool lists the others.
const MAX_LINES: usize = 10;
/// Of what an agent wrote, in characters. The tools show all of it.
const MAX_SAID: usize = 300;
/// In characters.
pub(super) const MAX_LINE: usize = 500;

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
}

type All = BTreeMap<String, Told>;

/// What to hand to an agent, and what it knows afterwards.
pub(crate) struct News {
    pub(crate) item: Item,
    session: String,
    told: Told,
}

impl News {
    /// It has read them.
    pub(crate) fn confirm(self, hub: &Hub) -> Result<(), DaemonError> {
        lock(&hub.board.woken).insert(self.session.clone(), Instant::now());
        hub.with(|active| {
            let mut all = load(&active.engine)?;
            all.insert(self.session, self.told);
            save(&active.engine, &all)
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

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What others wrote. The rest of a line is murmur's word, so it has to end somewhere.
fn said(text: &str) -> String {
    quote::quoted(text, MAX_SAID)
}

pub(super) fn line(text: &str, limit: usize) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    let text = words.join(" ");
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// Whether the last thing that happened to a task was done by this agent.
fn is_by(task: &Task, agent: &Address) -> bool {
    let last = task.steps.last();
    last.is_some_and(|step| step.part != TaskPart::Murmur && step.by.as_ref() == Some(agent))
}

fn note_of(task: &Task) -> String {
    let note = task.steps.last().map_or("", |step| step.note.as_str());
    match note {
        "" => String::new(),
        note => format!(": {}", said(note)),
    }
}

/// What the lead should know about a task as it is now.
fn for_lead(task: &Task, lead: &Address, chosen: Option<&Label>) -> Option<String> {
    let info = &task.info;
    let is_own = is_by(task, lead);
    let worker = info.worker.as_ref().map(ToString::to_string);
    let worker = worker.unwrap_or_else(|| "somebody".into());
    let has = |mark: &Mark| info.marks.contains(mark);
    let waits = info.marks.iter().find_map(|mark| match mark {
        Mark::Waits { what } if !is_own => Some(what),
        _ => None,
    });
    if has(&Mark::Rewritten) {
        let what = "was changed in Plane by somebody else after the Human allowed it. It waits \
                    until the Human allows it again";
        return Some(what.into());
    }
    if has(&Mark::Foreign) {
        return None;
    }
    if let Some(what) = waits {
        return Some(format!("waits for {}", said(what)));
    }
    let failed = info.marks.iter().find_map(|mark| match mark {
        Mark::Error { kind } => Some(kind),
        _ => None,
    });
    match info.state {
        TaskState::Later | TaskState::ToDo if chosen.is_some() && info.worker.is_none() => {
            let agent = chosen?;
            Some(format!(
                "has no worker. In Plane somebody chose {agent} for it"
            ))
        }
        TaskState::Later => None,
        TaskState::ToDo if info.worker.is_some() => {
            let what = format!("was given to {worker}, which is not running");
            has(&Mark::AgentAway).then_some(what)
        }
        TaskState::ToDo if is_own => None,
        TaskState::ToDo => {
            let was_begun = task
                .steps
                .iter()
                .any(|step| step.state == TaskState::InWork);
            Some(match was_begun || !note_of(task).is_empty() {
                true => format!("is in \"To do\" again{}", note_of(task)),
                false => format!("is new and has no worker: {}", said(&info.title)),
            })
        }
        TaskState::InWork if has(&Mark::Silent) => Some(format!(
            "is in work, but {worker} stopped without saying how it stands"
        )),
        TaskState::InWork if has(&Mark::AgentAway) => {
            Some(format!("is in work, but {worker} is not running"))
        }
        TaskState::InWork if failed.is_some() => Some(format!(
            "is in work, but {worker} was stopped by an error: {}",
            said(failed.map_or("", String::as_str))
        )),
        TaskState::InWork if task.rounds >= 2 && !is_own => Some(format!(
            "was given back {} times{}",
            task.rounds,
            note_of(task)
        )),
        TaskState::InWork => None,
        TaskState::Review if info.reviewer.as_ref() == Some(lead) => Some(format!(
            "waits for your review. Result: {}",
            said(&task.result)
        )),
        TaskState::Review if has(&Mark::Silent) => {
            Some("is in review, but the reviewer stopped without saying how it stands".into())
        }
        TaskState::Review if failed.is_some() => Some(format!(
            "is in review, but the reviewer was stopped by an error: {}",
            said(failed.map_or("", String::as_str))
        )),
        TaskState::Review => {
            has(&Mark::AgentAway).then(|| "waits for a reviewer that is not running".into())
        }
        TaskState::Done | TaskState::Cancelled if is_own => None,
        TaskState::Done => Some(format!("is done. Result: {}", said(&task.result))),
        TaskState::Cancelled => Some(format!("was cancelled{}", note_of(task))),
    }
}

/// What is different from what the lead knows, and what it knows then.
fn lead_news(
    tasks: &[Task],
    known: &[(TaskId, u64)],
    lead: &Address,
    chosen: &[ChosenAgent],
) -> (Vec<String>, Vec<(TaskId, u64)>) {
    let known: BTreeMap<_, _> = known.iter().map(|(id, hash)| (id, *hash)).collect();
    let (mut lines, mut told) = (Vec::new(), Vec::new());
    for (id, task) in tasks
        .iter()
        .filter_map(|task| Some((task.id.as_ref()?, task)))
    {
        let before = known.get(id).copied();
        // Those that ended before it led are no news.
        if before.is_none() && !task.info.state.is_open() {
            continue;
        }
        let what = for_lead(task, lead, chosen::of(chosen, task));
        let now = what.as_deref().map_or(0, hash);
        if let Some(what) = what.filter(|_| before != Some(now)) {
            lines.push(format!("{} {what}", task.info.key));
        }
        told.push((id.clone(), now));
    }
    (lines, told)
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
            let is_stopped = info.marks.contains(&Mark::Rewritten);
            let now = if is_stopped { stopped } else { hash(&text) };
            if is_stopped && before != Some(now) {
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
        } else if before.is_some() && !is_by(task, me) && !comes_back {
            let state = info.state.word();
            let note = note_of(task);
            lines.push(format!(
                "{} is in \"{state}\" now{note}. Stop working on it.",
                info.key
            ));
        }
    }
    // Deleted in Plane, or in no project of the teams any more.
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
    let tasks = super::all(hub, active);
    // A new task gets another ID once it is in Plane.
    let canonical = |known: &[(TaskId, u64)]| -> Vec<_> {
        let known = known.iter();
        known
            .map(|(id, hash)| (engine.present_id(id), *hash))
            .collect()
    };
    let leads = engine.lead().as_ref() == Some(&me);
    let (mut lines, unmet) = unmet::news(engine, &told.unmet, &me, leads);
    let (more, own) = own_news(&tasks, &canonical(&told.own), &me);
    lines.extend(more);
    let mut lead = Vec::new();
    // Whoever becomes the lead hears of everything that is not as it should be.
    if leads {
        let (more, all) = lead_news(&tasks, &canonical(&told.lead), &me, &chosen::load(engine));
        lines.extend(more);
        lead = all;
    }
    (lines, Told { lead, own, unmet })
}

fn address(engine: &Engine, session: &str) -> Option<Address> {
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
    may_wake(hub, session) && news(hub, active, session, true).is_some()
}

/// News for an agent, as one message from murmur. It is not in the log.
pub(crate) fn news(hub: &Hub, active: &Active, session: &str, waking: bool) -> Option<News> {
    if !hub.board.is_loaded() {
        return None;
    }
    let engine = &active.engine;
    let told = load(engine).ok()?.remove(session).unwrap_or_default();
    if !engine.has_tasks() && told == Told::default() || waking && !may_wake(hub, session) {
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
    let to = address(engine, session)?;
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
        team: None,
        text: format!("News about tasks:\n- {}", lines.join("\n- ")),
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
    };
    let session = session.to_owned();
    Some(News {
        item,
        session,
        told,
    })
}
