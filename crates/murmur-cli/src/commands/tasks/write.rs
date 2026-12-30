//! What a new task says, asked for in the same words as on the page.

use murmur_proto::{
    Failure, MAX_TITLE, MIN_TITLE, NamedAct, PlaneId, Refused, Status, TaskAct, TaskDraft,
};

use super::act::{TERMINAL, words};
use crate::{CliError, Env, args::Draft, commands::changes::refused, prompt::Offer, text::clean};

pub fn new(
    env: &mut Env,
    status: &Status,
    title: Option<String>,
    draft: Draft,
    project: Option<String>,
    later: bool,
) -> Result<NamedAct, CliError> {
    if status.plane.is_none() {
        return Err(refused(&Refused::PlaneNotConnected));
    }
    if !status.settings.tasks {
        return Err(refused(&Refused::TasksOff));
    }
    let project = project_for(env, status, project)?;
    env.note(
        "Everybody in the project can read it in Plane. Leave out passwords and private \
              things.",
    );
    Ok(TaskAct::New {
        team: None,
        project,
        draft: self::draft(env, title, draft, "")?,
        module: None,
        later,
    })
}

/// `None` if the room has only one, or none at all, which the daemon refuses.
fn project_for(
    env: &mut Env,
    status: &Status,
    typed: Option<String>,
) -> Result<Option<PlaneId>, CliError> {
    if let Some(typed) = typed {
        let found = super::project(status, &typed)?;
        return Ok(Some(found.id.clone()));
    }
    let projects = &status.settings.projects;
    if projects.len() < 2 {
        return Ok(None);
    }
    let names: Vec<_> = projects
        .iter()
        .map(|one| (clean(&one.key), clean(&one.name)))
        .collect();
    let offers: Vec<_> = names
        .iter()
        .map(|(key, name)| Offer::new(key, name))
        .collect();
    let place = env.choose("Which project?", &offers, "--project")?;
    Ok(Some(projects[place].id.clone()))
}

/// `now` is the title that the task has already.
pub fn draft(
    env: &mut Env,
    title: Option<String>,
    draft: Draft,
    now: &str,
) -> Result<TaskDraft, CliError> {
    let check = |text: &str| {
        let count = text.trim().chars().count();
        if (MIN_TITLE..=MAX_TITLE).contains(&count) {
            return Ok(());
        }
        Err(Failure {
            code: "cli.usage".into(),
            message: format!("the title has {count} characters"),
            why: "it is what everybody sees in lists".into(),
            fix: format!(
                "write {MIN_TITLE} to {MAX_TITLE} characters in everyday words, such as: \
                 Customers can pay by card"
            ),
        })
    };
    let title = match title {
        Some(title) => match check(&title) {
            Ok(()) => title,
            Err(Failure { message, fix, .. }) => return Err(CliError::Usage { message, fix }),
        },
        None => {
            let question = "What should somebody be able to do then?";
            env.ask_checked((question, now), &check, "a title", TERMINAL)?
        }
    };
    let is_asked = draft.why.is_none() || draft.done.is_none();
    let why = words(env, draft.why, "Why?")?;
    let done_when = words(env, draft.done, "How can anybody tell that it is done?")?;
    let not = match draft.not {
        Some(not) => not,
        None if is_asked => {
            let question = "What is not part of it? Enter for nothing: ";
            env.ask_line(question, "a text", TERMINAL)?
        }
        None => String::new(),
    };
    Ok(TaskDraft {
        title: title.trim().into(),
        why,
        done_when,
        not,
    })
}
