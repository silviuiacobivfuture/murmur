//! The command that checks a project. Its agents run it with their own permissions, and
//! murmur only looks whether it ended well. It never runs it by itself: an agent can
//! change what the command does, and would get around its own permissions that way.

use murmur_client::seen::{self, Tool, Used};
use murmur_core::Label;
use murmur_engine::Engine;
use murmur_proto::{Check, Held, ProjectInfo, Refused, Task, TaskProgram, TaskState};

use super::tried;
use crate::{
    DaemonError,
    hub::{Hub, now},
};

/// The command, if the check for it is on.
fn command(engine: &Engine, task: &Task) -> Option<String> {
    let settings = engine.room_settings();
    let is_on = settings.rules_of(&task.info.project).has(Check::Program);
    let is_it = |one: &ProjectInfo| one.key == task.info.project;
    let found = settings.projects.into_iter().find(is_it);
    found.filter(|_| is_on)?.program
}

/// Said with a task that somebody gets as work.
pub(super) fn ask(engine: &Engine, task: &Task) -> String {
    match command(engine, task) {
        Some(command) if !task.info.place.goal => format!(
            "\n\nBefore you say `finished`, run exactly this command, with nothing added and not \
             in the background, and repair what it finds: `{command}`"
        ),
        _ => String::new(),
    }
}

/// When it ended well for the last time, if nothing was changed or failed since.
fn passed(used: &[Used], command: &str, since: u64) -> Option<u64> {
    let mark = seen::mark(command);
    let mut passed = None;
    for one in used.iter().filter(|one| one.at >= since) {
        match one.what {
            Tool::Ran(ran) if ran == mark => passed = Some(one.at),
            Tool::Failed(ran) if ran == mark => passed = None,
            Tool::Edit => passed = None,
            _ => {}
        }
    }
    passed
}

/// Refuses to finish without it. Where the hooks of its Claude never said anything, it
/// passes, and the reviewer hears that murmur saw nothing.
pub(super) fn check(
    hub: &Hub,
    engine: &Engine,
    agent: &Label,
    task: &Task,
) -> Result<Option<TaskProgram>, DaemonError> {
    let Some(command) = command(engine, task) else {
        return Ok(None);
    };
    if task.info.state != TaskState::InWork {
        return Ok(None);
    }
    let session = engine.session_named(agent);
    let used = session.and_then(|session| seen::used(&hub.socket, &session));
    let passed = match used {
        None => None,
        Some(used) => {
            let passed = passed(&used, &command, tried::reached(hub, task));
            Some(passed.ok_or_else(|| Refused::Held(Held::NoCheck(command.clone())))?)
        }
    };
    Ok(Some(TaskProgram {
        command,
        passed,
        at: now(),
    }))
}

/// For the reviewer.
pub(super) fn seen(program: &TaskProgram) -> String {
    let command = &program.command;
    match program.passed {
        Some(passed) => {
            let minutes = program.at.saturating_sub(passed) / 60_000;
            let when = match minutes {
                0 => "less than a minute".into(),
                1 => "1 minute".into(),
                more => format!("{more} minutes"),
            };
            format!(
                "\n\nmurmur saw `{command}` pass {when} before it was finished. That does not \
                 show that the checks are good."
            )
        }
        None => format!("\n\nmurmur could not see whether `{command}` passed. Run it yourself."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_run_after_the_last_change_counts() {
        let check = seen::mark("scripts/check.sh");
        let all = |tools: &[Tool]| {
            let used = tools.iter().zip(10_u64..).map(|(tool, at)| Used {
                at,
                claude_session: "s".into(),
                what: tool.clone(),
            });
            used.collect::<Vec<_>>()
        };
        let (ran, failed) = (Tool::Ran(check), Tool::Failed(check));
        for (tools, expected) in [
            (vec![Tool::Edit, ran.clone()], Some(11)),
            (vec![ran.clone(), Tool::Other, Tool::Ran(1)], Some(10)),
            (vec![ran.clone(), Tool::Edit], None),
            (vec![ran.clone(), failed.clone()], None),
            (vec![failed.clone(), ran.clone()], Some(11)),
            // In the background, or with something added.
            (vec![Tool::Other], None),
            (vec![Tool::Ran(seen::mark("scripts/check.sh | tail"))], None),
            (vec![], None),
        ] {
            assert_eq!(
                passed(&all(&tools), "scripts/check.sh", 10),
                expected,
                "{tools:?}"
            );
        }
        // Before the work began.
        assert_eq!(passed(&all(&[ran]), "scripts/check.sh", 11), None);
    }
}
