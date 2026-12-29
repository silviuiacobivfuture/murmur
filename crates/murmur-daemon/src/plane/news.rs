//! The list of tasks that all of the Human's machines have, and what is new in it.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::Label;
use murmur_net::MAX_FRAME;
use murmur_proto::{MAX_TASK_TEXT, MAX_TASKS, SharedTasks, Task, TaskId, TaskState};

/// What fits into one message to another machine, with some room to spare.
const FITS: usize = MAX_FRAME - 16 * 1024;
/// When so many tasks appear at once in a project that had none, it was connected
/// just now, and none of them is news.
const FLOOD: usize = 20;
/// Kept until somebody takes them. After that the oldest are of no use.
const KEPT: usize = 500;
/// Of a task that ended, if not everything fits. In bytes.
const ENDED_TEXT: usize = 256;

/// Something that somebody did in Plane. What murmur wrote itself is never news.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct News {
    pub(crate) task: TaskId,
    /// Such as SHOP-12.
    pub(crate) key: String,
    pub(crate) what: Vec<Happened>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Happened {
    New,
    /// Its title or text is another one.
    Text,
    Moved {
        from: TaskState,
        to: TaskState,
    },
    Module,
    /// It was deleted or archived, or left the projects of the teams.
    Gone,
    /// Somebody set the label of an agent. That is a wish to the lead, since only
    /// the lead gives out tasks, and murmur took the label away again. Only the
    /// machine that asks Plane learns of it.
    Wish(Label),
}

type Known<'a> = BTreeMap<&'a TaskId, &'a Task>;

fn by_id(tasks: &[Task]) -> Known<'_> {
    let all = tasks.iter();
    all.filter_map(|task| Some((task.id.as_ref()?, task)))
        .collect()
}

fn project(id: &TaskId) -> Option<&str> {
    match id {
        TaskId::Plane { project, .. } => Some(&project.0),
        TaskId::New(_) => None,
    }
}

/// What is different between two lists.
pub(super) fn compare(before: &[Task], after: &[Task]) -> Vec<News> {
    let (old, new) = (by_id(before), by_id(after));
    let known: BTreeSet<_> = old.keys().filter_map(|id| project(id)).collect();
    let mut fresh: BTreeMap<_, usize> = BTreeMap::new();
    for id in new.keys().filter(|id| !old.contains_key(*id)) {
        *fresh.entry(project(id)).or_default() += 1;
    }
    // A full list left tasks out. Those that fit now are only new if Plane gave them
    // a higher number than all that were in it.
    let highest = |id: &TaskId| {
        let same = before.iter().filter(|task| {
            let known = task.id.as_ref().and_then(project);
            known.is_some() && known == project(id)
        });
        same.filter_map(number).max()
    };
    let was_out =
        |id: &TaskId, task: &Task| before.len() >= MAX_TASKS && number(task) <= highest(id);
    let mut news = Vec::new();
    let mut tell = |id: &TaskId, task: &Task, what: Vec<Happened>| {
        if !what.is_empty() {
            news.push(News {
                task: id.clone(),
                key: task.info.key.clone(),
                what,
            });
        }
    };
    for (id, task) in &new {
        let Some(old) = old.get(id) else {
            let is_known = project(id).is_some_and(|project| known.contains(project));
            let is_flood = !is_known && fresh.get(&project(id)) > Some(&FLOOD);
            if !is_flood && !was_out(id, task) && task.info.state.is_open() {
                tell(id, task, vec![Happened::New]);
            }
            continue;
        };
        let mut what = Vec::new();
        let (from, to) = (old.info.state, task.info.state);
        if from != to {
            what.push(Happened::Moved { from, to });
        }
        if old.info.title != task.info.title || !is_same_text(&old.text, &task.text) {
            what.push(Happened::Text);
        }
        if old.module != task.module {
            what.push(Happened::Module);
        }
        tell(id, task, what);
    }
    // More than fit are only left out, and not gone.
    if after.len() < MAX_TASKS {
        let gone = old.iter().filter(|(id, _)| !new.contains_key(*id));
        for (id, task) in gone.filter(|(_, task)| task.info.state.is_open()) {
            tell(id, task, vec![Happened::Gone]);
        }
    }
    news
}

/// Such as the 12 of SHOP-12.
fn number(task: &Task) -> Option<u64> {
    task.info.key.rsplit('-').next()?.parse().ok()
}

/// Texts are shortened when there are many, which is no change of a task.
fn is_same_text(old: &str, new: &str) -> bool {
    let (short, long) = match old.len() < new.len() {
        true => (old, new),
        false => (new, old),
    };
    short == long
        || short
            .strip_suffix(CUT)
            .is_some_and(|begin| long.starts_with(begin))
}

const CUT: &str = " […]";

/// Adds news to those that nobody took yet.
pub(super) fn add(all: &mut Vec<News>, new: Vec<News>) {
    for one in new {
        match all.iter_mut().find(|known| known.task == one.task) {
            Some(known) => {
                known.what.extend(one.what);
                settle(&mut known.what);
            }
            None => all.push(one),
        }
    }
    all.retain(|one| !one.what.is_empty());
    let over = all.len().saturating_sub(KEPT);
    all.drain(..over);
}

/// Several changes of a state are told as one, or as none if it is back.
fn settle(what: &mut Vec<Happened>) {
    let mut moves = what.iter().filter_map(|one| match one {
        Happened::Moved { from, to } => Some((*from, *to)),
        _ => None,
    });
    let first = moves.next();
    let last = moves.next_back().or(first);
    let mut seen: Vec<Happened> = Vec::new();
    for one in what.drain(..) {
        let is_move = matches!(one, Happened::Moved { .. });
        if !is_move && !seen.contains(&one) {
            seen.push(one);
        }
    }
    if let (Some((from, _)), Some((_, to))) = (first, last)
        && from != to
    {
        seen.push(Happened::Moved { from, to });
    }
    *what = seen;
}

/// Makes a list small enough for one message: the most important tasks, and if
/// that is not enough, shorter texts.
pub(super) fn fit(list: &mut SharedTasks) -> Option<String> {
    let rank = |task: &Task| match task.info.state {
        TaskState::InWork => 0,
        TaskState::Review => 1,
        TaskState::ToDo => 2,
        TaskState::Later => 3,
        TaskState::Done | TaskState::Cancelled => 4,
    };
    list.tasks
        .sort_by_key(|task| (rank(task), std::cmp::Reverse(task.info.since)));
    // A full list says that open ones are missing in it, so those that ended never
    // fill it up.
    let open = list.tasks.iter().filter(|task| task.info.state.is_open());
    let most = open.count().clamp(MAX_TASKS - 1, MAX_TASKS);
    list.tasks.truncate(most);
    let mut longest = MAX_TASK_TEXT;
    loop {
        let text = serde_json::to_string(list).ok()?;
        if text.len() <= FITS {
            return Some(text);
        }
        if longest == 0 {
            return None;
        }
        // First those that ended: nobody works by their texts.
        let is_first = longest == MAX_TASK_TEXT;
        longest = if longest > 64 { longest / 2 } else { 0 };
        for task in &mut list.tasks {
            match task.info.state.is_open() {
                true if is_first => {}
                true => shorten(&mut task.text, longest),
                false => shorten(&mut task.text, longest.min(ENDED_TEXT)),
            }
        }
    }
}

fn shorten(text: &mut String, longest: usize) {
    if text.len() > longest {
        text.truncate(text.floor_char_boundary(longest.saturating_sub(CUT.len())));
        if longest > 0 {
            text.push_str(CUT);
        }
    }
}

/// Whether another machine kept to the limits.
pub(super) fn is_fine(list: &SharedTasks) -> bool {
    list.tasks.len() <= MAX_TASKS
        && list
            .tasks
            .iter()
            .all(|task| task.text.len() <= MAX_TASK_TEXT)
}
