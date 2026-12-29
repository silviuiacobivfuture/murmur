//! `murmur policy`: for agents and machines anywhere in the room.

use murmur_core::{Address, Line, Policy, PolicySource, Verdict};
use murmur_proto::{
    AgentInfo, ApprovalOf, Change, MachineInfo, Reply, Request, Scope, Status, TeamAsk, TeamInfo,
};

use super::{
    NO_ROOM, Outcome,
    agents::{no_agents, policy_name, title},
    changes, finish, teams, when_back,
};
use crate::{
    CliError, Env,
    args::{self, Asker, Target},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    table::{cell, column, table},
    text::indent,
};

pub async fn run(env: &mut Env, command: Option<args::Policy>) -> Outcome {
    match command.unwrap_or(args::Policy::List) {
        args::Policy::List => list(env).await,
        args::Policy::Set {
            policy,
            target,
            asker,
        } => set(env, &target, Some(policy.parse()?), &asker).await,
        args::Policy::Clear { target, asker } => set(env, &target, None, &asker).await,
        args::Policy::Why { agent, from } => why(env, &agent, &from).await,
    }
}

async fn set(env: &mut Env, target: &Target, policy: Option<Policy>, asker: &Asker) -> Outcome {
    let given = target.target.as_deref();
    let is_team = given.is_some_and(|given| given.starts_with('@'));
    if !is_team && target.team.is_none() && asker.by.is_none() {
        return change(env, target, policy).await;
    }
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let of = match (given, &target.team) {
        (Some(_), Some(_)) if is_team => {
            return Err(CliError::Usage {
                message: "--in needs one agent, not a whole team".into(),
                fix: "leave out --in, or name the agent as agent@machine".into(),
            });
        }
        (Some(given), Some(team)) => ApprovalOf::Member {
            team: teams::find(&status, team)?.name.clone(),
            agent: given.parse()?,
        },
        (Some(given), None) if is_team => {
            ApprovalOf::Team(teams::find(&status, given)?.name.clone())
        }
        (Some(given), None) => match scope(given)? {
            Scope::Agent(agent) => ApprovalOf::Agent(agent),
            Scope::Machine(machine) => ApprovalOf::Machine(machine),
        },
        (None, _) => match this_machine(&status) {
            Some(machine) => ApprovalOf::Machine(machine.clone()),
            None => return finish(env, &Reply::Done, NO_ROOM),
        },
    };
    let whom = match &of {
        ApprovalOf::Machine(machine) => format!("for agents on {machine}"),
        ApprovalOf::Agent(agent) => format!("for {agent}"),
        ApprovalOf::Team(team) => format!("among the members of @{team}"),
        ApprovalOf::Member { team, agent } => format!("from @{team} for {agent}"),
    };
    let done = match policy {
        Some(policy) => format!(
            "Messages {whom} are now set to {}: {}.",
            policy_name(policy),
            effect(policy)
        ),
        None => format!("Messages {whom} have no setting of their own any more."),
    };
    let change = Change::Approval { of, policy };
    changes::propose(env, &mut daemon, &status, change, asker, &done).await
}

async fn why(env: &mut Env, agent: &str, from: &str) -> Outcome {
    let (from, to): (Address, Address) = (from.parse()?, agent.parse()?);
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Team(TeamAsk::Why {
        from: from.clone(),
        to: to.clone(),
    });
    let Reply::Why(verdict) = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&serde_json::json!({ "from": from, "to": to, "why": verdict }))?;
        return Ok(exit::OK);
    }
    let Verdict { policy, because } = verdict;
    let source = match because {
        Line::Member { team } => format!("{to} has a setting of its own in @{team}"),
        Line::Agent => format!("{to} has a setting of its own"),
        Line::Team { team } => format!("both are in @{team}, which has a setting"),
        Line::Machine => format!("{} has a setting for all of its agents", to.machine),
        Line::Default => "nothing is set, so murmur asks you".into(),
    };
    let text = format!(
        "Messages from {from} to {to}: {}, so {}.\nThis counts because {source}.",
        policy_name(policy),
        effect(policy)
    );
    env.print(&text)?;
    Ok(exit::OK)
}

/// For a machine or an agent, with or without a team.
async fn change(env: &mut Env, target: &Target, policy: Option<Policy>) -> Outcome {
    let given = target.target.as_deref().map(scope).transpose()?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let scope = match given {
        Some(scope) => scope,
        None => match this_machine(&status) {
            Some(machine) => Scope::Machine(machine.clone()),
            None => return finish(env, &murmur_proto::Reply::Done, NO_ROOM),
        },
    };
    let (who, machine, inherited) = match &scope {
        Scope::Agent(agent) => (
            agent.to_string(),
            agent.machine.clone(),
            "their machine's policy",
        ),
        Scope::Machine(machine) => (
            format!("agents on {machine}"),
            machine.clone(),
            "the default policy, ask",
        ),
    };
    let mut done = match policy {
        Some(policy) => format!(
            "Messages for {who} are now set to {}: {}.",
            policy_name(policy),
            effect(policy)
        ),
        None => format!("Messages for {who} now follow {inherited}."),
    };
    done += &when_back(&status, &machine);
    let reply = daemon
        .perform(env, &Request::SetPolicy { scope, policy })
        .await?;
    finish(env, &reply, &done)
}

fn scope(target: &str) -> Result<Scope, CliError> {
    Ok(if target.contains('@') {
        Scope::Agent(target.parse()?)
    } else {
        Scope::Machine(target.parse()?)
    })
}

fn effect(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => "you approve each one",
        Policy::Auto => "delivered at once, waking the agent",
        Policy::Inbox => "delivered on the agent's next turn",
        Policy::Block => "rejected, and the sender is told",
    }
}

async fn list(env: &mut Env) -> Outcome {
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        let policies: Vec<_> = agents(&status)
            .map(|(machine, agent)| {
                let address = format!("{}@{}", agent.name, machine.name);
                serde_json::json!({ "agent": address, "title": agent.title,
                    "policy": agent.policy })
            })
            .collect();
        let teams: Vec<_> = status.teams.iter().filter_map(team_json).collect();
        env.print_json(&serde_json::json!({ "policies": policies, "teams": teams }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if status.room.is_none() {
        NO_ROOM.into()
    } else if agents(&status).next().is_none() {
        look.hint(&no_agents(&status))
    } else {
        view(&look, &status)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn agents(status: &Status) -> impl Iterator<Item = (&MachineInfo, &AgentInfo)> {
    status
        .machines
        .iter()
        .flat_map(|machine| machine.agents.iter().map(move |agent| (machine, agent)))
}

fn view(look: &Look, status: &Status) -> String {
    let rows: Vec<_> = agents(status)
        .map(|(machine, agent)| {
            let source = match agent.policy.source {
                PolicySource::Agent => "the agent",
                PolicySource::Machine => "its machine",
                PolicySource::Default => "default",
            };
            vec![
                cell(Tone::Strong, title(agent)),
                format!("{}@{}", agent.name, machine.name).into(),
                policy_name(agent.policy.policy).into(),
                source.into(),
                cell(Tone::Quiet, effect(agent.policy.policy)),
            ]
        })
        .collect();
    let columns = [
        column("AGENT").flexible().optional(1),
        column("ADDRESS"),
        column("POLICY"),
        column("SET FOR").optional(3),
        column("MESSAGES ARE").flexible().optional(2),
    ];
    let mut text = table(look, &columns, &rows);
    let lines = team_lines(status);
    if !lines.is_empty() {
        text += &format!("\n{}", look.heading("In teams"));
        for line in lines {
            text += &indent(&line, 2, look.width);
        }
    }
    text + &look.hint(
        "Change it with `murmur policy set <policy> <machine, agent@machine or @team>`. \
         `murmur policy why <agent@machine> --from <agent@machine>` shows which one counts.",
    )
}

fn team_json(team: &TeamInfo) -> Option<serde_json::Value> {
    let settings = team.settings.as_ref()?;
    let members = settings.members.iter().filter(|one| one.approval.is_some());
    let members: Vec<_> = members
        .map(|one| {
            serde_json::json!({ "agent": one.agent, "policy": one.approval,
                "counts": one.counts })
        })
        .collect();
    let is_set = settings.approval.is_some() || !members.is_empty();
    is_set.then(|| {
        serde_json::json!({ "team": team.name, "policy": settings.approval,
            "members": members })
    })
}

fn team_lines(status: &Status) -> Vec<String> {
    let mut lines = Vec::new();
    for team in &status.teams {
        let Some(settings) = &team.settings else {
            continue;
        };
        if let Some(policy) = settings.approval {
            let name = policy_name(policy);
            lines.push(format!("@{}, among its members: {name}", team.name));
        }
        for one in &settings.members {
            if let Some(policy) = one.approval {
                let name = policy_name(policy);
                lines.push(format!("{} in @{}: {name}", one.agent, team.name));
            }
        }
    }
    lines
}
