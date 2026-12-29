//! What the asker needs from the engine: which projects there are, what was done to
//! tasks, and who works on them. All of it goes through here. The settings of
//! teams and the acts on tasks are built elsewhere; until they are there, nothing
//! is connected and nothing waits.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_engine::Engine;
use murmur_plane::Id;
use murmur_proto::{AgentRef, EntryId, SharedTasks, TaskDraft, TaskEntry, TaskId};

use crate::DaemonError;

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

/// What the asker still has to carry out, in order: `Engine::unsent`.
pub(super) fn unsent(_engine: &Engine) -> Vec<(EntryId, TaskEntry)> {
    #[cfg(test)]
    if let Some(acts) = super::tests::log::unsent(_engine) {
        return acts;
    }
    Vec::new()
}

/// Who works on each task, by the log. `None` while the engine does not tell: then
/// no label is judged.
pub(super) fn workers(_engine: &Engine) -> Option<BTreeMap<TaskId, AgentRef>> {
    #[cfg(test)]
    if let Some(workers) = super::tests::log::workers(_engine) {
        return Some(workers);
    }
    None
}

/// Notes what became of an act: `TaskAct::Carried`, by murmur itself.
pub(super) fn carried(
    _engine: &mut Engine,
    _entry: EntryId,
    _task: Option<TaskId>,
    _refused: Option<String>,
) -> Result<(), DaemonError> {
    #[cfg(test)]
    super::tests::log::carried(_engine, _entry, _task, _refused);
    Ok(())
}

/// Gives the engine the new list: `Engine::set_plane`.
pub(super) fn set_plane(_engine: &mut Engine, _list: Option<&SharedTasks>) {}

/// As the engine writes it for display, `murmur_engine::task_text`.
pub(super) fn text(draft: &TaskDraft) -> String {
    let parts = [
        ("", &draft.why),
        ("Done when: ", &draft.done_when),
        ("Not part of it: ", &draft.not),
    ];
    let parts = parts.iter().filter(|(_, text)| !text.trim().is_empty());
    let parts = parts.map(|(head, text)| format!("{head}{}", text.trim()));
    parts.collect::<Vec<_>>().join("\n\n")
}
