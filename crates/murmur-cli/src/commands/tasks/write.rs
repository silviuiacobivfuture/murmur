//! What a new task says, asked for in the same words as on the page.

use murmur_proto::{
    Failure, MAX_TITLE, MIN_TITLE, NamedAct, PlaneId, Refused, Status, TaskAct, TaskDraft, TeamInfo,
};

use super::{
    act::{TERMINAL, words},
    named_team, teams,
};
use crate::{CliError, Env, args::Draft, commands::changes::refused, prompt::Offer, text::clean};

pub fn new(
    env: &mut Env,
    status: &Status,
    title: Option<String>,
    draft: Draft,
    team: Option<String>,
    project: Option<String>,
    later: bool,
) -> Result<NamedAct, CliError> {
    if status.plane.is_none() {
        return Err(refused(&Refused::PlaneNotConnected));
    }
    let team = team_for(env, status, team)?;
    let project = project_for(env, team, project)?;
    let team = team.name.clone();
    env.note(
        "Everybody in the project can read it in Plane. Leave out passwords and private \
              things.",
    );
    Ok(TaskAct::New {
        team,
        project,
        draft: self::draft(env, title, draft, "")?,
        module: None,
        later,
    })
}

fn team_for<'a>(
    env: &mut Env,
    status: &'a Status,
    typed: Option<String>,
) -> Result<&'a TeamInfo, CliError> {
    let all = teams(status);
    if let Some(typed) = typed {
        let name = named_team(&typed)?;
        super::super::teams::find(status, name.as_str())?;
        let found = all.into_iter().find(|team| team.name == name);
        return found.ok_or_else(|| refused(&Refused::TasksOff));
    }
    match all.as_slice() {
        [] => Err(refused(&Refused::TasksOff)),
        [one] => Ok(one),
        several => {
            let names: Vec<_> = several
                .iter()
                .map(|team| format!("@{}", team.name))
                .collect();
            let offers: Vec<_> = names.iter().map(|name| Offer::new(name, "")).collect();
            let place = env.choose("Which team does it?", &offers, "--team")?;
            Ok(several[place])
        }
    }
}

/// `None` if the team has only one, or none at all, which the daemon refuses.
fn project_for(
    env: &mut Env,
    team: &TeamInfo,
    typed: Option<String>,
) -> Result<Option<PlaneId>, CliError> {
    let projects = team.settings.as_ref().map_or(&[][..], |now| &now.projects);
    if let Some(typed) = typed {
        let mut all = projects.iter();
        let found = all.find(|one| one.key.eq_ignore_ascii_case(&typed) || one.name == typed);
        let found = found.ok_or_else(|| {
            let keys: Vec<_> = projects.iter().map(|one| clean(&one.key)).collect();
            CliError::Usage {
                message: format!("@{} has no project {typed:?}", team.name),
                fix: match keys.is_empty() {
                    true => format!("run `murmur teams project {} add <key>`", team.name),
                    false => format!("use one of {}", keys.join(", ")),
                },
            }
        })?;
        return Ok(Some(found.id.clone()));
    }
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
