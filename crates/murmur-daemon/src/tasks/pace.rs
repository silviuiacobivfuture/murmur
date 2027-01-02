//! When agents write and when they test, for `TaskAsk::Pace`, and the change of phase that
//! murmur makes by itself. murmur only says what agents may do: it cannot hold back what
//! they run, and measures no more than the load of the whole machine.

use murmur_engine::{Engine, EngineError, next_phase, pace_now};
use murmur_proto::{
    Author, Change, PaceSet, Paces, PlaneId, ProjectPace, Refused, Task, WorkPhase,
};

use super::levels::named;
use crate::{
    DaemonError, changes,
    clients::By,
    hub::{Active, Hub, now},
};

/// How each project with checks stands now.
pub(super) fn all(active: &Active, tasks: &[Task]) -> Vec<ProjectPace> {
    let paces = active.engine.room_settings().paces.into_iter();
    paces.map(|pace| pace_now(pace, tasks)).collect()
}

fn id_of(engine: &Engine, key: &str) -> Option<PlaneId> {
    let projects = engine.room_settings().projects.into_iter();
    let mut found = projects.filter(|one| one.key == key);
    found.next().map(|one| one.id)
}

/// `project` is a key, or `None` for all. To set something, it can be left out only if
/// there is one project.
pub(crate) fn paces(
    hub: &Hub,
    project: Option<&str>,
    set: Option<PaceSet>,
    by: &By,
) -> Result<Paces, DaemonError> {
    if let Some(set) = set.filter(|set| !set.is_empty()) {
        let change = hub.with(|active| wanted(hub, active, project, set))?;
        hub.update(|engine| {
            match engine.make_change(changes::author(by), change, now()) {
                // It is like this already.
                Err(EngineError::Refused(Refused::ChangeNothing)) => Ok(()),
                other => Ok::<_, DaemonError>(other?),
            }
        })?;
        hub.changed();
    }
    hub.with(|active| {
        let mut projects = all(active, &super::all(hub, active));
        if project.is_some() {
            let (_, key) = named(&active.engine, project)?;
            projects.retain(|one| one.project == key);
        }
        Ok::<_, DaemonError>(Paces {
            projects,
            load: hub.fleet.gauges.load(),
        })
    })
}

fn wanted(
    hub: &Hub,
    active: &Active,
    project: Option<&str>,
    set: PaceSet,
) -> Result<Change, DaemonError> {
    let engine = &active.engine;
    let (id, key) = named(engine, project)?;
    let tasks = super::all(hub, active);
    let held = all(active, &tasks).into_iter();
    let held = held.filter(|one| one.project == key).next_back();
    let mut pace = held.ok_or_else(|| {
        Refused::Pace(format!(
            "murmur checks nothing in {key}, so agents write and test there as they like"
        ))
    })?;
    let rule = set.on(pace.rule);
    if set.phase == Some(WorkPhase::Test) && pace.phase != WorkPhase::Test {
        pace.rule = rule;
        pace.phase = WorkPhase::Test;
        // It would go back at once, and nobody would understand why.
        if next_phase(&pace, &tasks).is_some() {
            return Err(Refused::Pace(format!("no task of {key} is in work or in review")).into());
        }
    }
    Ok(Change::Pace {
        project: id,
        key,
        phase: set.phase,
        rule: (rule != pace.rule || set.phase.is_none()).then_some(rule),
        murmur: false,
    })
}

/// Goes to the next phase where everything is written, or everything is tested. Only the
/// machine that acts for the room does this.
pub(super) fn go_on(hub: &Hub) -> Result<(), DaemonError> {
    let changes = hub.with(|active| {
        let tasks = super::all(hub, active);
        let change = |pace: ProjectPace| {
            Some(Change::Pace {
                phase: Some(next_phase(&pace, &tasks)?),
                project: id_of(&active.engine, &pace.project)?,
                key: pace.project,
                rule: None,
                murmur: true,
            })
        };
        let changes = all(active, &tasks).into_iter().filter_map(change);
        Ok::<Vec<_>, DaemonError>(changes.collect())
    })?;
    for change in changes {
        match hub.update(|engine| engine.make_change(Author::Somebody, change, now())) {
            // Somebody changed it in the meantime.
            Ok(()) | Err(DaemonError::Engine(EngineError::Refused(_))) => {}
            Err(error) => return Err(error),
        }
        hub.changed();
    }
    Ok(())
}

/// How many threads of this machine tests should use, by the part that one agent has.
pub(super) fn threads(percent: u8) -> usize {
    let all = std::thread::available_parallelism().map_or(1, usize::from);
    (all * usize::from(percent) / 100).max(1)
}
