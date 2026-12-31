//! What a reviewer is asked to try, and whether it did anything at all before it says so.

use std::collections::BTreeMap;

use murmur_client::seen::{self, Tool};
use murmur_core::Label;
use murmur_engine::Engine;
use murmur_proto::{Check, Held, Refused, Task, TaskId, TaskState, points};

use crate::{
    DaemonError,
    hub::{Hub, lock, now},
};

/// Said with a task that arrives for review.
pub(super) fn how(engine: &Engine, task: &Task) -> String {
    let rules = engine.room_settings().rules_of(&task.info.project);
    if rules.is_off() || !rules.has(Check::Review) {
        return String::new();
    }
    let whole = match task.info.place.goal {
        true => {
            "\n\nThis is a whole goal. Somebody reviewed each of its tasks alone, so look for what \
             only shows when all of them are used together, one after the other."
        }
        false => "",
    };
    let each = match points(&task.text).len() {
        count if count > 1 && rules.has(Check::Proof) => {
            format!("one entry for each of the {count} points, in their order")
        }
        _ => "one entry".into(),
    };
    format!(
        "{whole}\n\nTry the result yourself, as somebody who needs it. If all of it is right, accept it \
         with `tried`: {each}, with what you did and what you saw. Else give it back."
    )
}

/// Remembers since when tasks are in review, as seen from here.
pub(super) fn note(hub: &Hub, tasks: &[Task]) {
    let mut reached = lock(&hub.board.reached);
    let before = std::mem::take(&mut *reached);
    let waiting = tasks.iter();
    let waiting = waiting.filter(|task| task.info.state == TaskState::Review);
    let ids = waiting.filter_map(|task| task.id.clone());
    *reached = ids
        .map(|id| {
            let since = before.get(&id).copied().unwrap_or_else(now);
            (id, since)
        })
        .collect::<BTreeMap<TaskId, u64>>();
}

/// When it came into review. The clock of another machine can be ahead, so what was seen
/// here counts if that was earlier.
fn reached(hub: &Hub, task: &Task) -> u64 {
    let steps = task.steps.iter().rev();
    let same = steps.take_while(|step| step.state == TaskState::Review);
    let said = same.last().map_or(task.info.since, |step| step.at);
    let id = task.id.as_ref();
    let seen = id.and_then(|id| lock(&hub.board.reached).get(id).copied());
    seen.map_or(said, |seen| seen.min(said))
}

/// Refuses a proof of somebody who did nothing but read. Where the hooks of its Claude
/// never said anything, nothing is known, and it passes.
pub(super) fn check(
    hub: &Hub,
    engine: &Engine,
    agent: &Label,
    task: &Task,
) -> Result<(), DaemonError> {
    let rules = engine.room_settings().rules_of(&task.info.project);
    if !rules.has(Check::Proof) || task.info.state != TaskState::Review {
        return Ok(());
    }
    let session = engine.session_named(agent);
    let used = session.and_then(|session| seen::used(&hub.socket, &session));
    let Some(used) = used else { return Ok(()) };
    let reached = reached(hub, task);
    let mut used = used.iter();
    match used.any(|one| one.what != Tool::None && one.at >= reached) {
        true => Ok(()),
        false => Err(Refused::Held(Held::NothingTried).into()),
    }
}
