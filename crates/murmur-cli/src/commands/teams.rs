//! `murmur teams`.

use murmur_core::{Address, Label, Named, known_name};
use murmur_proto::{Reply, Request, Status};

use super::{NO_ROOM, Outcome, finish, templates};
use crate::{
    CliError, Env,
    args::Teams,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{count, indent},
};

pub async fn run(env: &mut Env, command: Option<Teams>) -> Outcome {
    match command.unwrap_or(Teams::List) {
        Teams::List => list(env).await,
        Teams::New { team, template } => templates::new_team(env, &team, template.as_deref()).await,
        Teams::Template { command } => templates::run(env, command).await,
        Teams::Add { team, agents } => change(env, &team, &agents, true).await,
        Teams::Remove { team, agents } => change(env, &team, &agents, false).await,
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
    let member = |agent: &Address| match owner(status, agent) {
        Some(owner) => format!("{agent} of {owner}"),
        None => agent.to_string(),
    };
    let mut text = String::new();
    for team in &status.teams {
        let size = count(team.members.len(), "agent", "agents");
        let name = look.paint(Tone::Strong, &format!("@{}", team.name));
        text += &format!("{name}  {}\n", look.paint(Tone::Quiet, &size));
        let members: Vec<_> = team.members.iter().map(member).collect();
        text += &indent(&members.join(", "), 2, look.width);
        text.push('\n');
    }
    text + &look.hint("Send to a whole team with `murmur send @<team> <text>`.")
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
    let mut waits = None;
    for agent in &agents {
        let request = Request::SetTeam {
            team: team.clone(),
            agent: agent.clone(),
            member,
        };
        let reply = daemon.perform(env, &request).await?;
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
