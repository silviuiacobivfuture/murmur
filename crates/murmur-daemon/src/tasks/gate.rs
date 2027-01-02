//! One check of one task, of a goal or of all open tasks of a project, for
//! `TaskAsk::Gate`. To check less needs the PIN, as for a whole project.

use murmur_engine::Engine;
use murmur_proto::{Check, GateSet, Refused, Reply, Sender, Task, TaskId, TaskState};

use super::{
    give::{Asked, check_asked, shown},
    levels::named,
    resolve::find,
};
use crate::{
    DaemonError, changes,
    clients::By,
    hub::{Hub, now},
};

/// The tasks that it is about, and the one to show afterwards.
fn meant(
    engine: &Engine,
    (task, project): (Option<&str>, Option<&str>),
    (check, set): (Check, Option<GateSet>),
) -> Result<(Vec<Task>, Option<TaskId>), DaemonError> {
    let all = engine.tasks().into_iter();
    // One that is past this check has nothing more to do with it.
    let fits = |one: &Task| {
        let state = one.info.state;
        let can = state.is_open() && !one.info.place.goal;
        can && (set.is_none() || !check.is_past(state))
    };
    let Some(typed) = task else {
        let (_, key) = named(engine, project)?;
        let its = all.filter(|one| one.info.project == key && one.info.state != TaskState::Later);
        let its: Vec<_> = its.filter(fits).collect();
        if its.is_empty() {
            let why = format!("no open task of {key} has this check before it");
            return Err(Refused::Gate(why).into());
        }
        return Ok((its, None));
    };
    let id = find(engine, typed)?;
    let all: Vec<_> = all.collect();
    let one = all.iter().find(|one| one.id.as_ref() == Some(&id));
    let one = one.ok_or_else(|| Refused::TaskUnknown(typed.trim().to_owned()))?;
    let mut its = vec![one.clone()];
    if one.info.place.goal {
        let part = |other: &&Task| other.info.place.part_of.as_ref() == Some(&one.info.key);
        its.extend(all.iter().filter(part).filter(|one| fits(one)).cloned());
    }
    Ok((its, Some(id)))
}

pub(crate) fn gate(
    hub: &Hub,
    (task, project): (Option<&str>, Option<&str>),
    (check, set): (Check, Option<GateSet>),
    by: &By,
) -> Result<Reply, DaemonError> {
    let from = Sender::User;
    let asked = Asked::new(hub, &from, by);
    let done = hub.update(|engine| {
        check_asked(engine, &from, &asked)?;
        let (tasks, shown) = meant(engine, (task, project), (check, set))?;
        let settings = engine.room_settings();
        let loosens = tasks.iter().any(|one| {
            let is_on = match set {
                Some(set) => set == GateSet::On,
                None => settings.rules_of(&one.info.project).has(check),
            };
            settings.rules_at(&one.info).has(check) && !is_on
        });
        changes::check_human(engine, by, loosens)?;
        let ids = tasks.into_iter().filter_map(|one| one.id).collect();
        engine.set_gates(&asked.author, ids, (check, set), now())?;
        Ok::<_, DaemonError>(shown)
    })?;
    hub.changed();
    shown(hub, done)
}
