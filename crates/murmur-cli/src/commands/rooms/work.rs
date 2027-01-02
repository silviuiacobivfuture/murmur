//! What changes how a room works. Texts and roles change at once. What decides who
//! may do something without the Human goes through `changes`.

use std::path::Path;

use murmur_core::Address;
use murmur_proto::{
    AgentRoles, Change, Finisher, Language, PlaneId, PlaneProject, ProjectRef, Reply, Request,
    RoomAsk, RoomPatch, RoomSettings, Sender, Status, WorkRole,
};

use super::show;
use crate::{
    CliError, Env,
    args::{Asker, FinisherWord, Others, RoleWord, RoomText, Switch, Writer, language},
    commands::{NO_ROOM, Outcome, changes, finish, plane},
    daemon::Daemon,
    prompt::Offer,
    text::clean,
};

type Patch = RoomPatch<Address>;

/// Where the text comes from that is not on the command line.
pub struct Source<'a> {
    pub file: Option<&'a Path>,
    pub back: bool,
}

pub async fn text(
    env: &mut Env,
    what: RoomText,
    text: Option<String>,
    source: Source<'_>,
    writer: &Writer,
) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let text = match text {
        _ if source.back => before(&status.settings, what)?,
        Some(text) => text,
        None => read(env, source.file)?,
    };
    let (patch, done) = patch(what, text)?;
    patch.check().map_err(|error| changes::refused(&error))?;
    write(env, &mut daemon, &status, patch, writer, &done).await
}

pub async fn role(env: &mut Env, agent: &str, roles: &[RoleWord], writer: &Writer) -> Outcome {
    let agent: Address = agent.parse()?;
    if roles.len() > 1 && roles.contains(&RoleWord::None) {
        return Err(CliError::Usage {
            message: "`none` cannot be together with a role".into(),
            fix: "name all roles that the agent has from now on, or only `none`".into(),
        });
    }
    let mut roles: Vec<WorkRole> = roles.iter().filter_map(|word| word.role()).collect();
    roles.sort_unstable();
    roles.dedup();
    let done = match show::words(&roles).join(" and ") {
        none if none.is_empty() => format!("{agent} gets no tasks any more."),
        words => format!("{agent} is {words} now."),
    };
    let patch = Patch {
        roles: vec![AgentRoles { agent, roles }],
        ..Patch::default()
    };
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    write(env, &mut daemon, &status, patch, writer, &done).await
}

/// The project with this key, for an agent that is still to come.
pub async fn project_ref(
    env: &mut Env,
    daemon: &mut Daemon,
    typed: &str,
) -> Result<ProjectRef, CliError> {
    let projects = plane::reachable(env, daemon).await?;
    let found = named(&projects, typed)?;
    Ok(ProjectRef {
        id: found.id.clone(),
        key: found.key.clone(),
        review: review_state(found, None)?,
    })
}

pub async fn project(
    env: &mut Env,
    agent: &str,
    typed: Option<String>,
    review: Option<&str>,
    asker: &Asker,
) -> Outcome {
    let agent: Address = agent.parse()?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let is_none = |typed: &str| typed.eq_ignore_ascii_case("none");
    let (project, done) = if typed.as_deref().is_some_and(is_none) {
        (None, format!("{agent} works in no project any more."))
    } else {
        if typed.is_none() && !env.can_ask() {
            return Err(CliError::NeedsInput {
                what: "a project",
                flag: "its key, such as SHOP, after the agent",
            });
        }
        let projects = plane::reachable(env, &mut daemon).await?;
        let found = match &typed {
            Some(typed) => named(&projects, typed)?,
            None => choose(env, &agent, &projects)?,
        };
        let key = clean(&found.key);
        let mut done = format!("{agent} can read and change the tasks in {key} now.");
        if !status.settings.tasks {
            done += " Tasks are still off: `murmur room tasks on`.";
        }
        let project = ProjectRef {
            id: found.id.clone(),
            key: found.key.clone(),
            review: review_state(found, review)?,
        };
        (Some(project), done)
    };
    let change = Change::Work { agent, project };
    changes::propose(env, &mut daemon, &status, change, asker, &done).await
}

pub async fn tasks(env: &mut Env, switch: Switch, asker: &Asker) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let on = switch == Switch::On;
    let done = match (on, status.settings.projects.is_empty()) {
        (true, false) => "The agents work on tasks from Plane now.",
        (true, true) => {
            "Tasks are on. Now choose which project an agent works in: `murmur room project \
             <agent@machine>`."
        }
        (false, _) => "The agents get no more tasks. They stay in Plane.",
    };
    let change = Change::RoomTasks { on };
    changes::propose(env, &mut daemon, &status, change, asker, done).await
}

pub async fn finisher(env: &mut Env, who: FinisherWord, asker: &Asker) -> Outcome {
    let (finisher, done) = match who {
        FinisherWord::Reviewer => (Finisher::Reviewer, "A reviewer finishes tasks now."),
        FinisherWord::Me => (Finisher::Human, "Each finished task waits for you now."),
    };
    propose(env, Change::RoomFinisher { finisher }, asker, done).await
}

pub async fn others(env: &mut Env, what: Others, asker: &Asker) -> Outcome {
    let allowed = what == Others::Begin;
    let done = match allowed {
        true => "The lead begins what others write in Plane now.",
        false => "You are asked before a task that others write begins.",
    };
    propose(env, Change::RoomLeadBegins { allowed }, asker, done).await
}

async fn propose(
    env: &mut Env,
    change: murmur_proto::NamedChange,
    asker: &Asker,
    done: &str,
) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    changes::propose(env, &mut daemon, &status, change, asker, done).await
}

fn read(env: &mut Env, file: Option<&Path>) -> Result<String, CliError> {
    let Some(file) = file else {
        return env.read_text().map(|text| text.trim().to_owned());
    };
    let path = env.absolute(file);
    let text = std::fs::read_to_string(&path);
    let text = text.map_err(|error| CliError::Input(format!("{}: {error}", path.display())))?;
    Ok(text.trim().to_owned())
}

fn before(now: &RoomSettings, what: RoomText) -> Result<String, CliError> {
    let before = match what {
        RoomText::Purpose => now.purpose.before.clone(),
        RoomText::Done => now.done.before.clone(),
        RoomText::Rules => now.rules.before.clone(),
        RoomText::Language => None,
    };
    before.ok_or_else(|| CliError::Usage {
        message: "there is no text before this one".into(),
        fix: "run `murmur room` to see what is there".into(),
    })
}

fn patch(what: RoomText, text: String) -> Result<(Patch, String), CliError> {
    let is_empty = text.trim().is_empty();
    let mut patch = Patch::default();
    let (word, field) = match what {
        RoomText::Language => {
            let chosen = language(&text).ok_or_else(|| {
                let codes: Vec<_> = Language::ALL.iter().map(|one| one.code()).collect();
                CliError::Usage {
                    message: format!("there is no language {text:?}"),
                    fix: format!("use one of {}", codes.join(", ")),
                }
            })?;
            patch.language = Some(chosen);
            let done = format!("Agents write tasks in {} now.", chosen.name());
            return Ok((patch, done));
        }
        RoomText::Purpose => {
            patch.purpose = Some(text);
            ("purpose", "what the room is for")
        }
        RoomText::Done => {
            patch.done = Some(text);
            ("done", "what done means")
        }
        RoomText::Rules => {
            patch.rules = Some(text);
            ("rules", "the rules")
        }
    };
    let did = if is_empty { "Removed" } else { "Wrote" };
    let done = format!("{did} {field}. `murmur room set {word} --back` undoes it.");
    Ok((patch, done))
}

async fn write(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    patch: Patch,
    writer: &Writer,
    done: &str,
) -> Outcome {
    let from = writer.sender()?;
    unlock(env, daemon, status, &from).await?;
    let request = Request::Room(RoomAsk::Change { from, patch });
    let reply = daemon.perform(env, &request).await;
    changes::ended(env, reply, done)
}

/// Agents keep to what the Human wrote. Without the PIN it only counts as a proposal
/// of somebody on this machine.
pub async fn unlock(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    from: &Sender,
) -> Result<(), CliError> {
    if *from == Sender::User && changes::is_by_hand(env) {
        daemon.unlock(env, status).await?;
    }
    Ok(())
}

fn choose<'a>(
    env: &mut Env,
    agent: &Address,
    projects: &'a [PlaneProject],
) -> Result<&'a PlaneProject, CliError> {
    let usable: Vec<_> = projects.iter().filter(|one| one.writes).collect();
    if usable.is_empty() {
        return Err(CliError::Usage {
            message: "the key opens no project where agents can work".into(),
            fix: "add the account of the key to a project in Plane, with the role Member".into(),
        });
    }
    let names: Vec<_> = usable
        .iter()
        .map(|one| (clean(&one.key), clean(&one.name)))
        .collect();
    let offers: Vec<_> = names
        .iter()
        .map(|(key, name)| Offer::new(key, name))
        .collect();
    let question = format!("Which project does {agent} work in?");
    let place = env.choose(&question, &offers, "its key after the agent")?;
    Ok(usable[place])
}

fn named<'a>(projects: &'a [PlaneProject], typed: &str) -> Result<&'a PlaneProject, CliError> {
    let is_it = |one: &&PlaneProject| typed.eq_ignore_ascii_case(&one.key) || typed == one.name;
    let found = projects.iter().find(is_it).ok_or_else(|| {
        let usable = projects.iter().filter(|one| one.writes);
        let keys: Vec<_> = usable.map(|one| clean(&one.key)).collect();
        CliError::Usage {
            message: format!("there is no project {typed:?} here"),
            fix: match keys.is_empty() {
                true => "run `murmur plane look` to see what murmur can reach".into(),
                false => format!("use one of {}", keys.join(", ")),
            },
        }
    })?;
    if found.writes {
        return Ok(found);
    }
    let key = clean(&found.key);
    Err(CliError::Usage {
        message: format!("murmur can only read {key}, so agents cannot work there"),
        fix: format!("add the account of the key to {key} in Plane with the role Member"),
    })
}

fn review_state(project: &PlaneProject, typed: Option<&str>) -> Result<Option<PlaneId>, CliError> {
    let Some(typed) = typed else {
        return Ok(project.review.clone());
    };
    if typed.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let name = typed.to_lowercase();
    let mut states = project.started.iter();
    if let Some(state) = states.find(|state| state.name.to_lowercase() == name) {
        return Ok(Some(state.id.clone()));
    }
    let names: Vec<_> = project.started.iter().map(|one| clean(&one.name)).collect();
    let key = clean(&project.key);
    Err(CliError::Usage {
        message: format!("{key} has no state {typed:?} for work under way"),
        fix: match names.is_empty() {
            true => "leave out --review, and murmur marks it with a label".into(),
            false => format!("use one of {}, or none", names.join(", ")),
        },
    })
}
