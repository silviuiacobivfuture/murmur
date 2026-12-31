//! What a reviewer is asked to try, and whether it did anything at all before it says so.

use std::collections::BTreeMap;

use murmur_client::seen::{self, Tool};
use murmur_core::Label;
use murmur_engine::Engine;
use murmur_proto::{Check, Held, Refused, Task, TaskId, TaskProgram, TaskState, points};

use super::program;
use crate::{
    DaemonError,
    hub::{Hub, lock, now},
};

/// Said with a task that arrives for review. `program`: what was seen of the command of
/// the project.
pub(super) fn how(engine: &Engine, task: &Task, program: Option<&TaskProgram>) -> String {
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
    let seen = program.map(program::seen).unwrap_or_default();
    format!(
        "{whole}{seen}\n\nTry the result yourself, as somebody who needs it. If all of it is right, accept it \
         with `tried`: {each}, with what you did and what you saw. Else give it back."
    )
}

/// Remembers since when tasks are in work or in review, as seen from here.
pub(super) fn note(hub: &Hub, tasks: &[Task]) {
    let mut reached = lock(&hub.board.reached);
    let before = std::mem::take(&mut *reached);
    let begun = tasks.iter().filter(|task| is_begun(task));
    let begun = begun.filter_map(|task| Some((task.id.clone()?, task.info.state)));
    *reached = begun
        .map(|(id, state)| {
            let known = before.get(&id).filter(|(before, _)| *before == state);
            let since = known.map_or_else(now, |(_, since)| *since);
            (id, (state, since))
        })
        .collect::<BTreeMap<TaskId, (TaskState, u64)>>();
}

fn is_begun(task: &Task) -> bool {
    matches!(task.info.state, TaskState::InWork | TaskState::Review)
}

/// When it came into its state. The clock of another machine can be ahead, so what was seen
/// here counts if that was earlier.
pub(super) fn reached(hub: &Hub, task: &Task) -> u64 {
    let steps = task.steps.iter().rev();
    let same = steps.take_while(|step| step.state == task.info.state);
    let said = same.last().map_or(task.info.since, |step| step.at);
    let id = task.id.as_ref();
    let seen = id.and_then(|id| lock(&hub.board.reached).get(id).copied());
    let seen = seen.filter(|(state, _)| *state == task.info.state);
    seen.map_or(said, |(_, seen)| seen.min(said))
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
