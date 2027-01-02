//! How strictly murmur checks the work in each project, for `TaskAsk::Levels`. One
//! request reads and sets it, from every screen and machine of the Human.

use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Change, FlowRules, Level, PlaneId, ProjectInfo, ProjectLevel, ProjectLevels, Refused,
};

use crate::{
    DaemonError, changes,
    clients::By,
    hub::{Hub, now},
};

/// `project` is a key, or `None` for all. To set something, it can be left out only
/// if there is one project.
pub(crate) fn levels(
    hub: &Hub,
    project: Option<&str>,
    (level, program): (Option<Level>, Option<String>),
    by: &By,
) -> Result<ProjectLevels, DaemonError> {
    if let Some(level) = level {
        hub.update(|engine| {
            let (project, key) = named(engine, project)?;
            let level = Change::Level {
                project,
                key,
                level: level.tidy(),
                first: false,
            };
            change(engine, level, by)
        })?;
    }
    if let Some(program) = program {
        hub.update(|engine| {
            let (project, key) = named(engine, project)?;
            let program = Change::Program {
                project,
                key,
                command: Some(program.trim().to_owned()).filter(|typed| !typed.is_empty()),
            };
            change(engine, program, by)
        })?;
    }
    hub.with(|active| {
        let settings = active.engine.room_settings();
        let (finisher, begins) = (settings.finisher, settings.lead_begins);
        let mut all = settings.projects;
        if let Some(typed) = project {
            all = vec![find(all, Some(typed))?];
        }
        all.sort_by(|a, b| a.key.cmp(&b.key));
        let projects = all.into_iter().map(|one| ProjectLevel {
            rules: FlowRules::new(&one.level, finisher, begins),
            id: one.id,
            project: one.key,
            name: one.name,
            level: one.level,
            program: one.program,
        });
        Ok::<_, DaemonError>(ProjectLevels {
            projects: projects.collect(),
        })
    })
}

fn find(all: Vec<ProjectInfo>, typed: Option<&str>) -> Result<ProjectInfo, DaemonError> {
    let keys: Vec<_> = all.iter().map(|one| one.key.clone()).collect();
    let is_it = |one: &ProjectInfo| match typed {
        Some(typed) => typed.trim().eq_ignore_ascii_case(&one.key),
        None => keys.len() == 1,
    };
    let found = all.into_iter().find(is_it);
    found.ok_or_else(|| {
        let refused = match typed {
            _ if keys.is_empty() => Refused::NoProject,
            Some(typed) => Refused::PlaneProject(typed.trim().to_owned()),
            None => Refused::TaskForm(format!(
                "it does not say for which project, {}",
                keys.join(" or ")
            )),
        };
        refused.into()
    })
}

pub(super) fn named(
    engine: &Engine,
    typed: Option<&str>,
) -> Result<(PlaneId, String), DaemonError> {
    let found = find(engine.room_settings().projects, typed)?;
    Ok((found.id, found.key))
}

/// To check more needs nothing. To check less needs the Human, like every change by
/// which more passes without them.
fn change(engine: &mut Engine, change: Change, by: &By) -> Result<(), DaemonError> {
    let outcome = match engine.preview(&change) {
        Err(EngineError::Refused(Refused::ChangeNothing)) => return Ok(()),
        outcome => outcome?,
    };
    if outcome.loosens {
        changes::check_yes(engine, by, &outcome)?;
    }
    Ok(engine.make_change(changes::author(by), change, now())?)
}
