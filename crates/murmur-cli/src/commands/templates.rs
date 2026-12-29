//! `murmur teams template`: texts for new teams, to keep, to use and to share.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};

use murmur_client::ClientError;
use murmur_core::{Named, check_name};
use murmur_proto::{
    Failure, MAX_TEMPLATE, Refused, Reply, Request, Sender, TeamAsk, TeamPatch, TeamRole, Template,
    TemplateFrom, TemplateInfo,
};

use super::{Outcome, agents::policy_name, finish};
use crate::{
    CliError, Env,
    args::Templates,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, count, indent},
};

pub async fn run(env: &mut Env, command: Option<Templates>) -> Outcome {
    match command.unwrap_or(Templates::List) {
        Templates::List => list(env).await,
        Templates::Show { name } => {
            let found = find(env, &name).await?;
            if env.json {
                env.print_json(&found)?;
                return Ok(exit::OK);
            }
            env.print(&in_full(&env.look(), &found.template))?;
            Ok(exit::OK)
        }
        Templates::Save {
            team,
            name,
            about,
            replace,
        } => {
            let from = TemplateFrom::Team {
                team: check_name(Named::Team, &team)?,
                name: check_name(Named::Template, &name)?,
                about: about.unwrap_or_default(),
            };
            save(env, from, replace).await
        }
        Templates::Export { name, file } => export(env, &name, file).await,
        Templates::Import { file, replace, yes } => import(env, &file, replace, yes.yes).await,
        Templates::Delete { name } => {
            let name = check_name(Named::Template, &name)?;
            let done = format!("Deleted the template {name}. No team changes by that.");
            let request = Request::Team(TeamAsk::DeleteTemplate { name });
            super::perform(env, &request, &done).await
        }
    }
}

/// `murmur teams new`.
pub(super) async fn new_team(env: &mut Env, team: &str, template: Option<&str>) -> Outcome {
    let team = check_name(Named::Team, team)?;
    let from = Sender::User;
    let mut done =
        format!("Created @{team}. `murmur teams add {team} <agent@machine>` adds agents.");
    let ask = match template {
        Some(name) => {
            let found = find(env, name).await?.template;
            if !found.roles.is_empty() {
                done += &format!("\nIt is made for {}.", roles(&found));
            }
            TeamAsk::FromTemplate {
                from,
                team,
                template: found.name,
            }
        }
        None => TeamAsk::Change {
            from,
            team,
            patch: TeamPatch::default(),
            why: String::new(),
        },
    };
    let mut daemon = Daemon::connect(env).await?;
    let reply = daemon.perform(env, &Request::Team(ask)).await?;
    if env.json || reply == Reply::Done {
        return finish(env, &reply, &done);
    }
    // The team is there. Only what the template wishes for waits.
    done += "\nThe template also wishes for settings that only the Human can allow. They wait in \
             murmur's window, on the page and on the phone, and nothing of them counts yet.";
    finish(env, &Reply::Done, &done)
}

async fn all(env: &mut Env) -> Result<Vec<TemplateInfo>, CliError> {
    let request = Request::Team(TeamAsk::Templates);
    match Daemon::connect(env).await?.request(env, &request).await? {
        Reply::Templates { templates } => Ok(templates),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn find(env: &mut Env, name: &str) -> Result<TemplateInfo, CliError> {
    let mut all = all(env).await?.into_iter();
    let found = all.find(|info| info.template.name.as_str() == name.trim());
    found.ok_or_else(|| refused(Refused::TemplateUnknown(clean(name))))
}

fn refused(error: Refused) -> CliError {
    CliError::Client(ClientError::Refused(Failure::from(&error)))
}

fn roles(template: &Template) -> String {
    let places = template.roles.iter().map(|place| match place.role {
        TeamRole::Worker => count(place.count.into(), "worker", "workers"),
        TeamRole::Reviewer => count(place.count.into(), "reviewer", "reviewers"),
    });
    places.collect::<Vec<_>>().join(" and ")
}

async fn list(env: &mut Env) -> Outcome {
    let all = all(env).await?;
    if env.json {
        env.print_json(&serde_json::json!({ "templates": all }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut text = String::new();
    for TemplateInfo { template, built_in } in &all {
        let name = look.paint(Tone::Strong, template.name.as_str());
        let whose = if *built_in { "" } else { "  yours" };
        text += &format!("{name}{}\n", look.paint(Tone::Quiet, whose));
        for line in [clean(&template.about), roles(template)] {
            if !line.is_empty() {
                text += &indent(&line, 2, look.width);
                text.push('\n');
            }
        }
    }
    env.print(&(text + &look.hint("Use one with `murmur teams new <team> --template <name>`.")))?;
    Ok(exit::OK)
}

/// Everything that is in it, since agents would read it as the rules of their team.
fn in_full(look: &Look, template: &Template) -> String {
    let mut text = look.paint(Tone::Strong, template.name.as_str());
    let mut part = |title: &str, lines: Vec<String>| {
        let mut lines = lines.into_iter().filter(|line| !line.is_empty()).peekable();
        if lines.peek().is_some() {
            text += &format!("\n{}", look.paint(Tone::Quiet, title));
        }
        for line in lines {
            text += &format!("\n{}", indent(&line, 2, look.width));
        }
    };
    let lines = |text: &str| text.lines().map(clean).collect::<Vec<_>>();
    part("About", lines(&template.about));
    part("Purpose", lines(&template.purpose));
    part("Done means", lines(&template.done));
    part("Rules", lines(&template.rules));
    let hints = template.roles.iter().map(|place| {
        let one = Template {
            roles: vec![place.clone()],
            ..template.clone()
        };
        format!("{}. {}", roles(&one), clean(&place.hint))
    });
    part("Made for", hints.collect());
    let approval = template.wishes.approval;
    let mut wishes: Vec<_> = approval
        .map(|policy| format!("Approvals in the team: {}", policy_name(policy)))
        .into_iter()
        .collect();
    if template.wishes.tasks {
        wishes.push("Tasks".into());
    }
    part("Asks the Human for", wishes);
    text
}

async fn save(env: &mut Env, from: TemplateFrom, replace: bool) -> Outcome {
    let name = match &from {
        TemplateFrom::Team { name, .. } => name,
        TemplateFrom::File(template) => &template.name,
    };
    let done = format!(
        "Saved the template {name}. `murmur teams new <team> --template {name}` uses it, and \
         `murmur teams template export {name}` makes a file of it."
    );
    let request = Request::Team(TeamAsk::SaveTemplate { from, replace });
    super::perform(env, &request, &done).await
}

fn place(env: &Env, file: &Path) -> PathBuf {
    env.folder.join(file)
}

fn failed(path: &Path) -> impl FnOnce(std::io::Error) -> CliError {
    move |error| CliError::File {
        path: path.to_owned(),
        detail: error.to_string(),
    }
}

async fn export(env: &mut Env, name: &str, file: Option<PathBuf>) -> Outcome {
    let mut template = find(env, name).await?.template;
    // True only here.
    template.by_human = false;
    let text = serde_json::to_string_pretty(&template);
    let text = text.map_err(|error| CliError::Output(error.to_string()))?;
    let Some(file) = file else {
        env.print(&text)?;
        return Ok(exit::OK);
    };
    let path = place(env, &file);
    // Nothing that is there is ever overwritten.
    let made = std::fs::File::create_new(&path);
    let mut made = made.map_err(failed(&path))?;
    made.write_all(format!("{text}\n").as_bytes())
        .map_err(failed(&path))?;
    let done = format!(
        "Wrote {}. No agent, machine, project or key is in it. Read the texts before you share it.",
        clean(&file.to_string_lossy())
    );
    finish(env, &Reply::Done, &done)
}

/// A file that is no template, or a device that never ends, is not read to its end.
fn read(path: &Path) -> Result<Template, CliError> {
    let file = std::fs::File::open(path).map_err(failed(path))?;
    let mut bytes = Vec::new();
    file.take(MAX_TEMPLATE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(failed(path))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| refused(Refused::Template("it is not a text file in UTF-8".into())))?;
    Template::read(&text).map_err(refused)
}

async fn import(env: &mut Env, file: &Path, replace: bool, yes: bool) -> Outcome {
    let template = read(&place(env, file))?;
    if !yes {
        let look = env.err_look();
        env.note(&in_full(&look, &template));
        env.note("This is from a file. Agents of a team that uses it follow these texts.");
        env.confirm("Save it as a template?", false)?;
    }
    save(env, TemplateFrom::File(template), replace).await
}
