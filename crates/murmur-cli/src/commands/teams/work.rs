//! What changes a team. Texts and roles change at once. What decides who may do
//! something without the Human goes through `changes`.

use std::path::Path;

use murmur_core::{Address, Label, NameCheck, Named, check_name};
use murmur_proto::{
    Change, Finisher, Language, MemberRoles, PlaneAsk, PlaneId, PlaneProject, Reply, Request,
    Status, TeamAsk, TeamInfo, TeamPatch, Written,
};

use super::show;
use crate::{
    CliError, Env,
    args::{
        AddRemove, Asker, FinisherWord, Others, RoleWord, Switch, TeamText, TeamWork, language,
    },
    commands::{Outcome, changes, finish},
    daemon::Daemon,
    error::exit,
    refused::Refused,
    text::clean,
};

pub async fn run(env: &mut Env, work: TeamWork) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    match work {
        TeamWork::Show { team } => show(env, &status, &team),
        TeamWork::Set {
            team,
            what,
            text,
            file,
            back,
            asker,
        } => {
            let team = find(&status, &team)?;
            let text = match text {
                _ if back => before(team, what)?,
                Some(text) => text,
                None => read(env, file.as_deref())?,
            };
            let (patch, done) = patch(&team.name, what, &text)?;
            patch.check().map_err(|error| changes::refused(&error))?;
            write(env, &mut daemon, &status, &team.name, patch, &asker, &done).await
        }
        TeamWork::Role {
            team,
            agent,
            roles,
            asker,
        } => {
            let team = find(&status, &team)?.name.clone();
            let agent: Address = agent.parse()?;
            if roles.len() > 1 && roles.contains(&RoleWord::None) {
                return Err(CliError::Usage {
                    message: "`none` cannot be together with a role".into(),
                    fix: "name all roles that the agent has from now on, or only `none`".into(),
                });
            }
            let mut roles: Vec<_> = roles.into_iter().filter_map(RoleWord::role).collect();
            roles.sort_unstable();
            roles.dedup();
            let done = match show::words(&roles).join(" and ") {
                none if none.is_empty() => format!("{agent} gets no tasks of @{team} any more."),
                words => format!("In @{team}, {agent} is {words} now."),
            };
            let patch = TeamPatch {
                roles: vec![MemberRoles { agent, roles }],
                ..TeamPatch::default()
            };
            write(env, &mut daemon, &status, &team, patch, &asker, &done).await
        }
        TeamWork::Rename { team, name, asker } => {
            let team = find(&status, &team)?.name.clone();
            let taken: Vec<_> = status.teams.iter().map(|team| team.name.clone()).collect();
            let check = NameCheck::new(Named::Team).taken(&taken).now(&team);
            let name = check.check(&name)?;
            let done = format!("@{team} is called @{name} now. Everything stays with it.");
            let patch = TeamPatch {
                name: Some(name),
                ..TeamPatch::default()
            };
            let change = Change::Team { team, patch };
            changes::propose(env, &mut daemon, &status, change, &asker, &done).await
        }
        TeamWork::Delete { team, yes, asker } => {
            let team = find(&status, &team)?.name.clone();
            // An agent only asks for it, and then the Human is asked.
            if asker.by.is_none() {
                env.confirm(
                    &format!("Delete @{team} with its texts, roles and settings?"),
                    yes.yes,
                )?;
            }
            let done = format!("Deleted @{team}. Its agents and the messages stay.");
            let patch = TeamPatch {
                deleted: true,
                ..TeamPatch::default()
            };
            let change = Change::Team { team, patch };
            changes::propose(env, &mut daemon, &status, change, &asker, &done).await
        }
        TeamWork::Tasks {
            team,
            switch,
            asker,
        } => {
            let found = find(&status, &team)?;
            let team = found.name.clone();
            let on = switch == Switch::On;
            let has_project = found
                .settings
                .as_ref()
                .is_some_and(|now| !now.projects.is_empty());
            let done = match (on, has_project) {
                (true, true) => format!("Agents of @{team} work on tasks from Plane now."),
                (true, false) => format!(
                    "Tasks are on for @{team}. It needs a project: `murmur teams project {team} \
                     add <key>`."
                ),
                (false, _) => format!("Agents of @{team} get no more tasks. They stay in Plane."),
            };
            let change = Change::Tasks { team, on };
            changes::propose(env, &mut daemon, &status, change, &asker, &done).await
        }
        TeamWork::Project {
            team,
            what,
            project,
            review,
            asker,
        } => {
            let team = find(&status, &team)?;
            let (change, done) = match what {
                AddRemove::Remove => given(team, &project)?,
                AddRemove::Add => {
                    let ask = Request::Plane(PlaneAsk::Projects);
                    let Reply::PlaneProjects { projects } = daemon.request(env, &ask).await? else {
                        return Err(CliError::UnexpectedReply);
                    };
                    new_project(&team.name, &projects, &project, review.as_deref())?
                }
            };
            changes::propose(env, &mut daemon, &status, change, &asker, &done).await
        }
        TeamWork::Finisher { team, who, asker } => {
            let team = find(&status, &team)?.name.clone();
            let (finisher, done) = match who {
                FinisherWord::Reviewer => (
                    Finisher::Reviewer,
                    format!("A reviewer finishes the tasks of @{team} now."),
                ),
                FinisherWord::Me => (
                    Finisher::Human,
                    format!("Each finished task of @{team} waits for you now."),
                ),
            };
            let change = Change::Finisher { team, finisher };
            changes::propose(env, &mut daemon, &status, change, &asker, &done).await
        }
        TeamWork::Others { team, what, asker } => {
            let team = find(&status, &team)?.name.clone();
            let allowed = what == Others::Begin;
            let done = match allowed {
                true => format!("The lead begins what others write for @{team} now."),
                false => {
                    format!("You are asked before a task that others write for @{team} begins.")
                }
            };
            let change = Change::LeadBegins { team, allowed };
            changes::propose(env, &mut daemon, &status, change, &asker, &done).await
        }
    }
}

/// A change to a team that does not exist would create it, so a name with a
/// mistake in it has to stop here.
pub fn find<'a>(status: &'a Status, typed: &str) -> Result<&'a TeamInfo, CliError> {
    let name = check_name(Named::Team, typed)?;
    let mut teams = status.teams.iter();
    let found = teams.find(|team| team.name == name);
    found.ok_or_else(|| Refused::UnknownTeam(name).into())
}

fn show(env: &mut Env, status: &Status, team: &str) -> Outcome {
    let team = find(status, team)?;
    if env.json {
        env.print_json(&serde_json::json!({ "team": team }))?;
    } else {
        let text = show::full(&env.look(), status, team);
        env.print(&text)?;
    }
    Ok(exit::OK)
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

fn before(team: &TeamInfo, what: TeamText) -> Result<String, CliError> {
    let settings = team.settings.as_ref();
    let written: Option<&Written> = settings.and_then(|now| match what {
        TeamText::Purpose => Some(&now.purpose),
        TeamText::Done => Some(&now.done),
        TeamText::Rules => Some(&now.rules),
        TeamText::Language => None,
    });
    let before = written.and_then(|written| written.before.clone());
    before.ok_or_else(|| CliError::Usage {
        message: "there is no text before this one".into(),
        fix: format!("run `murmur teams show {}` to see what it has", team.name),
    })
}

fn patch(
    team: &Label,
    what: TeamText,
    text: &str,
) -> Result<(TeamPatch<Address>, String), CliError> {
    let mut patch = TeamPatch::default();
    let field = match what {
        TeamText::Language => {
            let chosen = language(text).ok_or_else(|| {
                let codes: Vec<_> = Language::ALL.iter().map(|one| one.code()).collect();
                CliError::Usage {
                    message: format!("there is no language {text:?}"),
                    fix: format!("use one of {}", codes.join(", ")),
                }
            })?;
            patch.language = Some(chosen);
            let done = format!("@{team} writes tasks in {} now.", chosen.name());
            return Ok((patch, done));
        }
        TeamText::Purpose => {
            patch.purpose = Some(text.to_owned());
            "what it is for"
        }
        TeamText::Done => {
            patch.done = Some(text.to_owned());
            "when work is done"
        }
        TeamText::Rules => {
            patch.rules = Some(text.to_owned());
            "the rules"
        }
    };
    let did = if text.trim().is_empty() {
        "Removed"
    } else {
        "Wrote"
    };
    let done = format!(
        "{did} {field} of @{team}. `murmur teams set {team} {} --back` undoes it.",
        match what {
            TeamText::Purpose => "purpose",
            TeamText::Done => "done",
            TeamText::Rules => "rules",
            TeamText::Language => "language",
        }
    );
    Ok((patch, done))
}

async fn write(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    team: &Label,
    patch: TeamPatch<Address>,
    asker: &Asker,
    done: &str,
) -> Outcome {
    let from = asker.sender()?;
    // Agents keep to what the Human wrote. Without the PIN it only counts as a
    // proposal of somebody on this machine.
    if from == murmur_proto::Sender::User && changes::is_by_hand(env) {
        daemon.unlock(env, status).await?;
    }
    let request = Request::Team(TeamAsk::Change {
        from,
        team: team.clone(),
        patch,
        why: asker.why.clone().unwrap_or_default(),
    });
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, done)
}

fn is_key(typed: &str, key: &str, name: &str) -> bool {
    typed.eq_ignore_ascii_case(key) || typed == name
}

fn unknown_project(typed: &str, keys: &[String]) -> CliError {
    CliError::Usage {
        message: format!("there is no project {typed:?} here"),
        fix: match keys {
            [] => "run `murmur plane look` to see what murmur can reach".into(),
            keys => format!("use one of {}", keys.join(", ")),
        },
    }
}

/// One that the team has, to take it away. Plane is not needed for that.
fn given(team: &TeamInfo, typed: &str) -> Result<(murmur_proto::NamedChange, String), CliError> {
    let projects = team.settings.as_ref().map_or(&[][..], |now| &now.projects);
    let found = projects
        .iter()
        .find(|one| is_key(typed, &one.key, &one.name));
    let found = found.ok_or_else(|| {
        let keys: Vec<_> = projects.iter().map(|one| clean(&one.key)).collect();
        unknown_project(typed, &keys)
    })?;
    let done = format!(
        "Agents of @{} no longer reach {}.",
        team.name,
        clean(&found.key)
    );
    let change = Change::Project {
        team: team.name.clone(),
        project: found.id.clone(),
        key: found.key.clone(),
        on: false,
        review: None,
    };
    Ok((change, done))
}

fn new_project(
    team: &Label,
    projects: &[PlaneProject],
    typed: &str,
    review: Option<&str>,
) -> Result<(murmur_proto::NamedChange, String), CliError> {
    let found = projects
        .iter()
        .find(|one| is_key(typed, &one.key, &one.name));
    let found = found.ok_or_else(|| {
        let usable = projects.iter().filter(|one| one.writes);
        let keys: Vec<_> = usable.map(|one| clean(&one.key)).collect();
        unknown_project(typed, &keys)
    })?;
    let key = clean(&found.key);
    if !found.writes {
        return Err(CliError::Usage {
            message: format!("murmur can only read {key}, so agents cannot work there"),
            fix: format!("add murmur's account to {key} in Plane with the role Member"),
        });
    }
    let review = review_state(found, review)?;
    let change = Change::Project {
        team: team.clone(),
        project: found.id.clone(),
        key: found.key.clone(),
        on: true,
        review,
    };
    let done = format!("Agents of @{team} can read and change the tasks in {key} now.");
    Ok((change, done))
}

fn review_state(project: &PlaneProject, typed: Option<&str>) -> Result<Option<PlaneId>, CliError> {
    let Some(typed) = typed else {
        return Ok(project.review.clone());
    };
    if typed.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let typed_name = typed.to_lowercase();
    let mut states = project.started.iter();
    let found = states.find(|state| state.name.to_lowercase() == typed_name);
    match found {
        Some(state) => Ok(Some(state.id.clone())),
        None => {
            let names: Vec<_> = project.started.iter().map(|one| clean(&one.name)).collect();
            Err(CliError::Usage {
                message: format!(
                    "{} has no state {typed:?} for work under way",
                    clean(&project.key)
                ),
                fix: match names.is_empty() {
                    true => "leave out --review, and murmur marks it with a label".into(),
                    false => format!("use one of {}, or none", names.join(", ")),
                },
            })
        }
    }
}
