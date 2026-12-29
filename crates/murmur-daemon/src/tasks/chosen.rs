//! Agents that somebody chose for a task in Plane, by a label. Only the lead gives
//! out tasks, so it is told. Only the machine that asks Plane sees such a label,
//! and takes it away at once. So it is kept here and told to the other machines.

use murmur_core::Label;
use murmur_engine::Engine;
use murmur_proto::{ChosenAgent, Task, TaskId, TaskState};

use crate::{
    DaemonError,
    hub::Hub,
    plane::{self, Happened},
};

/// In the settings of the room.
const CHOSEN: &str = "tasks_chosen";
/// More are not kept, the oldest go first.
const MAX_CHOSEN: usize = 200;

pub(crate) fn load(engine: &Engine) -> Vec<ChosenAgent> {
    let stored = engine.setting(CHOSEN).ok().flatten();
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    stored.and_then(read).unwrap_or_default()
}

/// Whether the lead still has to choose somebody.
fn is_free(tasks: &[Task], id: &TaskId) -> bool {
    tasks.iter().any(|task| {
        task.id.as_ref() == Some(id)
            && matches!(task.info.state, TaskState::Later | TaskState::ToDo)
            && task.info.worker.is_none()
    })
}

/// Takes what is new here and on the other machines of the Human. Whatever was
/// decided is dropped.
pub(super) fn gather(hub: &Hub) -> Result<(), DaemonError> {
    // All else in there shows in the tasks themselves, which are not forgotten
    // when the daemon ends.
    let mut new = Vec::new();
    for news in plane::take_news(hub) {
        for happened in news.what {
            if let Happened::Wish(agent) = happened {
                let task = news.task.clone();
                new.push(ChosenAgent { task, agent });
            }
        }
    }
    let is_changed = hub.with(|active| {
        let engine = &active.engine;
        let before = load(engine);
        let mut all = before.clone();
        let others = engine.machines().into_iter();
        let others = others.filter(|(id, _)| *id != engine.id() && engine.is_same_human(*id));
        for (id, _) in others {
            let facts = hub.fleet.of(id).unwrap_or_default();
            for one in facts.chosen {
                // What was seen here is as new or newer.
                if all.iter().all(|known| known.task != one.task) {
                    all.push(one);
                }
            }
        }
        for one in new {
            all.retain(|known| known.task != one.task);
            all.push(one);
        }
        if !all.is_empty() {
            let tasks = engine.tasks();
            all.retain(|one| is_free(&tasks, &one.task));
        }
        let over = all.len().saturating_sub(MAX_CHOSEN);
        all.drain(..over);
        if all == before {
            return Ok(false);
        }
        let json = serde_json::to_vec(&all).unwrap_or_default();
        engine.set_setting(CHOSEN, &json)?;
        Ok::<_, DaemonError>(true)
    })?;
    if is_changed {
        hub.changed();
    }
    Ok(())
}

/// Who was chosen for a task.
pub(super) fn of<'a>(chosen: &'a [ChosenAgent], task: &Task) -> Option<&'a Label> {
    let mut chosen = chosen.iter();
    let one = chosen.find(|one| Some(&one.task) == task.id.as_ref())?;
    Some(&one.agent)
}
