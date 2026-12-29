//! `murmur teams`.

mod show;
mod work;

use murmur_core::{Address, Label, Named, known_name};
use murmur_proto::{Change, Reply, Request, Status};
pub use show::tasks;
pub use work::find;

use super::{
    NO_ROOM, Outcome,
    changes::{self, settings},
    finish, templates,
};

use crate::{
    CliError, Env,
    args::{Asker, Teams},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean_lines, count, indent},
};

pub async fn run(env: &mut Env, command: Option<Teams>) -> Outcome {
    match command.unwrap_or(Teams::List) {
        Teams::List => list(env).await,
        Teams::New { team, template } => templates::new_team(env, &team, template.as_deref()).await,
        Teams::Template { command } => templates::run(env, command).await,
        Teams::Add { team, agents } => change(env, &team, &agents, true).await,
        Teams::Remove { team, agents } => change(env, &team, &agents, false).await,
        Teams::Work(work) => work::run(env, work).await,
    }
}

async fn list(env: &mut Env) -> Outcome {
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        env.print_json(&serde_json::json!({ "teams": status.teams }))?;
        return Ok(exit::OK);
    }
    let text = if status.room.is_none() {
        NO_ROOM.into()
    } else if status.teams.is_empty() {
        "No teams yet. Create one with `murmur teams add <team> <agent@machine>...`.".into()
    } else {
        view(&env.look(), &status)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// Whom an agent belongs to, if that is another Human.
fn owner(status: &Status, agent: &Address) -> Option<String> {
    let mut machines = status.machines.iter();
    let machine = machines.find(|machine| machine.name == agent.machine)?;
    let name = machine.human.as_ref();
    let name = name.map_or("another Human".into(), ToString::to_string);
    machine.is_foreign.then_some(name)
}

/// What it means for them that their agents are in a team.
fn shared(status: &Status, team: &Label, agents: &[Address]) -> String {
    let theirs = |agent: &Address| {
        let owner = owner(status, agent)?;
        Some(format!(
            "\n{agent} belongs to {owner}, who sees everything that is written to @{team} and \
             approves what reaches this agent."
        ))
    };
    agents.iter().filter_map(theirs).collect()
}

fn view(look: &Look, status: &Status) -> String {
    let mut text = String::new();
    for team in &status.teams {
        let size = count(team.members.len(), "agent", "agents");
        let name = look.paint(Tone::Strong, &format!("@{}", team.name));
        text += &format!("{name}  {}\n", look.paint(Tone::Quiet, &size));
        if let Some(settings) = &team.settings {
            let purpose = clean_lines(&settings.purpose.text);
            if !purpose.trim().is_empty() {
                text += &indent(purpose.trim(), 2, look.width);
            }
        }
        let member = |agent| show::member(status, team, agent);
        let members: Vec<_> = team.members.iter().map(member).collect();
        text += &indent(&members.join(", "), 2, look.width);
        if let Some(settings) = &team.settings {
            text += &indent(&format!("Tasks: {}", show::tasks(settings)), 2, look.width);
        }
        text.push('\n');
    }
    text + &look.hint(
        "All about one: `murmur teams show <team>`. Send to all of it: `murmur send @<team> \
         <text>`.",
    )
}

async fn change(env: &mut Env, team: &str, agents: &[String], member: bool) -> Outcome {
    // `@team` is how teams are written everywhere else.
    let team = known_name(Named::Team, team)?;
    let agents = agents
        .iter()
        .map(|agent| agent.parse())
        .collect::<Result<Vec<Address>, _>>()
        .map_err(CliError::from)?;
    let mut daemon = Daemon::connect(env).await?;
    let before = daemon.status().await?;
    // Then somebody could write to somebody in another way, which the Human sees
    // before it happens.
    let has_approvals = settings(&before, &team).is_some_and(|now| {
        now.approval.is_some() || now.members.iter().any(|one| one.approval.is_some())
    });
    let mut waits = None;
    for agent in &agents {
        let reply = if has_approvals {
            let change = Change::Member {
                team: team.clone(),
                agent: agent.clone(),
                member,
                settings: Vec::new(),
            };
            changes::make(env, &mut daemon, &before, change, &Asker::default()).await?
        } else {
            let request = Request::SetTeam {
                team: team.clone(),
                agent: agent.clone(),
                member,
            };
            daemon.perform(env, &request).await?
        };
        waits = Some(reply).filter(|reply| *reply != Reply::Done).or(waits);
    }
    if let Some(waits) = waits {
        return finish(env, &waits, "");
    }
    let names: Vec<_> = agents.iter().map(ToString::to_string).collect();
    let names = names.join(", ");
    let done = if member {
        let status = daemon.status().await?;
        format!(
            "Added {names} to @{team}.{}",
            shared(&status, &team, &agents)
        )
    } else {
        format!("Took {names} out of @{team}.")
    };
    finish(env, &Reply::Done, &done)
}
