//! Projects in which agents work free of the checks. The tools refuse nothing there that
//! is only about how a text is written.

use murmur_proto::{PlaneId, RoomSettings};

use crate::{form::Fault, identity::Identity};

/// Whether agents are free of the checks in a project. `None`: the only one there is.
pub(super) fn is_free_project(settings: &RoomSettings, project: Option<&PlaneId>) -> bool {
    let mut projects = settings.projects.iter();
    let found = match project {
        Some(id) => projects.find(|one| one.id == *id),
        None => projects.next().filter(|_| settings.projects.len() == 1),
    };
    found.is_some_and(|one| settings.is_free(&one.key))
}

/// The same for the project of a task, which its key begins with.
pub(super) fn is_free(me: &Identity, task: &str) -> bool {
    let mut open = me.status.tasks.iter();
    let listed = open.find(|one| one.key.eq_ignore_ascii_case(task.trim()));
    let by_key = || {
        task.trim()
            .rsplit_once('-')
            .map(|(key, _)| key.to_uppercase())
    };
    let key = listed.map(|one| one.project.clone()).or_else(by_key);
    key.is_some_and(|key| me.status.settings.is_free(&key))
}

/// Where agents are free, only what must never leave the machine is refused.
pub(super) fn let_pass(result: Result<(), Fault>, is_free: bool) -> Result<(), Fault> {
    match result {
        Err(Fault::Unsure(_)) if is_free => Ok(()),
        result => result,
    }
}
