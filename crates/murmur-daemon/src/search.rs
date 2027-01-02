//! Search over the room, and the history of what was decided in it.

use murmur_engine::Words;
use murmur_proto::{FOUND_AT_ONCE, FindAsk, Findings, Past, Reply, TaskInfo};

use crate::{DaemonError, clients::By, hub::Hub, tasks};

/// So that no task takes the place of a message.
const MOST_TASKS: usize = 20;

pub(crate) fn handle(hub: &Hub, ask: FindAsk, by: &By) -> Result<Reply, DaemonError> {
    hub.with(|active| {
        Ok::<_, DaemonError>(match ask {
            FindAsk::Words {
                text,
                before,
                limit,
            } => {
                let Some(words) = Words::new(&text) else {
                    return Ok(Reply::Found(Findings::default()));
                };
                let limit = usize::from(limit.clamp(1, FOUND_AT_ONCE));
                let (items, next) = active.engine.find(&words, by.reads, before, limit)?;
                let tasks = match before {
                    None => found_tasks(hub, active, &words),
                    Some(_) => Vec::new(),
                };
                Reply::Found(Findings { items, tasks, next })
            }
            FindAsk::Past {
                kind,
                agent,
                before,
                limit,
            } => {
                let limit = usize::from(limit.clamp(1, FOUND_AT_ONCE));
                let (lines, next) = active.engine.past(kind, agent.as_ref(), before, limit)?;
                Reply::Past(Past { lines, next })
            }
        })
    })
}

/// By their key, title or text. Open ones first.
fn found_tasks(hub: &Hub, active: &crate::hub::Active, words: &Words) -> Vec<TaskInfo> {
    if active.engine.no_tasks_because(true).is_some() {
        return Vec::new();
    }
    let all = tasks::all(hub, active).into_iter();
    let found = all.filter(|task| words.are_in(&[&task.info.key, &task.info.title, &task.text]));
    found.map(|task| task.info).take(MOST_TASKS).collect()
}
