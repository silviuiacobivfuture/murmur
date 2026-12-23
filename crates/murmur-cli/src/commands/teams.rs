//! `murmur teams`.

use murmur_core::{Address, Label};
use murmur_proto::{Reply, Request, TeamInfo};

use super::{NO_SESSION, Outcome, finish};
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
    let text = if status.session.is_none() {
        NO_SESSION.into()
    } else if status.teams.is_empty() {
        "No teams yet. Create one with `murmur teams add <team> <agent@machine>...`.".into()
    } else {
        view(&env.look(), &status.teams)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn view(look: &Look, teams: &[TeamInfo]) -> String {
    let mut text = String::new();
    for team in teams {
        let size = count(team.members.len(), "agent", "agents");
        let name = look.paint(Tone::Strong, &format!("@{}", team.name));
        text += &format!("{name}  {}\n", look.paint(Tone::Quiet, &size));
        let members: Vec<_> = team.members.iter().map(ToString::to_string).collect();
        text += &indent(&members.join("  "), 2, look.width);
        text.push('\n');
    }
    text + &look.hint("Send to a whole team with `murmur send @<team> <text>`.")
}

async fn change(env: &mut Env, team: &str, agents: &[String], member: bool) -> Outcome {
    // `@team` is how teams are written everywhere else.
    let team: Label = team.strip_prefix('@').unwrap_or(team).parse()?;
    let agents = agents
        .iter()
        .map(|agent| agent.parse())
        .collect::<Result<Vec<Address>, _>>()
        .map_err(CliError::from)?;
    let mut daemon = Daemon::connect(env).await?;
    for agent in &agents {
        let request = Request::SetTeam {
            team: team.clone(),
            agent: agent.clone(),
            member,
        };
        daemon.perform(env, &request).await?;
    }
    let names: Vec<_> = agents.iter().map(ToString::to_string).collect();
    let names = names.join(", ");
    let done = if member {
        format!("Added {names} to @{team}.")
    } else {
        format!("Took {names} out of @{team}.")
    };
    finish(env, &Reply::Done, &done)
}
