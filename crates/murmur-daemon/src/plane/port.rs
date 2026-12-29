//! What the asker needs from the engine: which projects there are, what was done to
//! tasks, and who works on them. All of it goes through here.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_engine::Engine;
use murmur_plane::Id;
use murmur_proto::{AgentRef, Author, EntryId, PlaneKey, Task, TaskAct, TaskEntry, TaskId};

use crate::{DaemonError, hub::now};

/// A project that the Human gave to a team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Given {
    pub(super) id: Id,
    pub(super) key: String,
    pub(super) name: String,
    pub(super) team: Label,
    /// The state that stands for Review, by its ID or name. `None` if a label does.
    pub(super) review: Option<String>,
}

/// The key as it may be used now: only for the Plane that the Human allowed for this
/// room, wherever the key came from, and with whom they say they are there.
pub(super) fn usable(engine: &Engine, key: &PlaneKey) -> Option<PlaneKey> {
    is_allowed(engine, &key.address, &key.workspace).then(|| PlaneKey {
        you: engine.you_in_plane().cloned(),
        ..key.clone()
    })
}

pub(super) fn is_allowed(engine: &Engine, address: &str, workspace: &str) -> bool {
    engine.allowed_plane() == Some((address, workspace))
}

/// The projects of all teams that work with tasks. Nothing else is ever asked for.
pub(super) fn given(engine: &Engine) -> Vec<Given> {
    #[cfg(test)]
    if let Some(given) = super::tests::log::given(engine) {
        return given;
    }
    let mut all: Vec<Given> = Vec::new();
    for team in engine.teams() {
        let Some(settings) = team.settings.filter(|settings| settings.tasks) else {
            continue;
        };
        for project in settings.projects {
            // Whatever is no ID cannot be asked for.
            let Ok(id) = project.id.0.parse() else {
                continue;
            };
            if all.iter().all(|given| given.id != id) {
                all.push(Given {
                    id,
                    key: project.key,
                    name: project.name,
                    team: team.name.clone(),
                    review: project.review,
                });
            }
        }
    }
    all
}

/// What the asker still has to carry out, in order.
pub(super) fn unsent(engine: &Engine) -> Vec<(EntryId, TaskEntry)> {
    #[cfg(test)]
    if let Some(acts) = super::tests::log::unsent(engine) {
        return acts;
    }
    engine.unsent()
}

/// Who works on each task, by the log.
pub(super) fn workers(engine: &Engine) -> Option<BTreeMap<TaskId, AgentRef>> {
    #[cfg(test)]
    if let Some(workers) = super::tests::log::workers(engine) {
        return workers;
    }
    let machines: BTreeMap<_, _> = engine
        .machines()
        .into_iter()
        .map(|(id, name)| (name.to_string(), id))
        .collect();
    let worker = |task: Task| {
        let worker = task.info.worker?;
        let machine = *machines.get(worker.machine.as_str())?;
        let agent = worker.agent;
        Some((task.id?, AgentRef { machine, agent }))
    };
    Some(engine.tasks().into_iter().filter_map(worker).collect())
}

/// Notes what became of an act, by murmur itself. Returns the entry that says so.
pub(super) fn carried(
    engine: &mut Engine,
    entry: EntryId,
    task: Option<TaskId>,
    refused: Option<String>,
) -> Result<Option<EntryId>, DaemonError> {
    #[cfg(test)]
    if super::tests::log::carried(engine, entry, task.as_ref(), refused.as_deref()) {
        return Ok(None);
    }
    let act = TaskAct::Carried {
        entry,
        task,
        refused,
    };
    let told = engine.act_alone(Author::Somebody, act, Vec::new(), now())?;
    Ok(Some(told))
}
