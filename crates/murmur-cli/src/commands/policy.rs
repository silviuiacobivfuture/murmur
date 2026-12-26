//! `murmur policy`: for agents and machines anywhere in the session.

use murmur_core::{Policy, PolicySource};
use murmur_proto::{AgentInfo, MachineInfo, Request, Scope, Status};

use super::{
    NO_SESSION, Outcome,
    agents::{no_agents, policy_name, title},
    finish, when_back,
};
use crate::{
    CliError, Env,
    args::{self, Target},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    table::{cell, column, table},
};

pub async fn run(env: &mut Env, command: Option<args::Policy>) -> Outcome {
    match command.unwrap_or(args::Policy::List) {
        args::Policy::List => list(env).await,
        args::Policy::Set { policy, target } => change(env, &target, Some(policy.parse()?)).await,
        args::Policy::Clear { target } => change(env, &target, None).await,
    }
}

async fn change(env: &mut Env, target: &Target, policy: Option<Policy>) -> Outcome {
    let given = target.target.as_deref().map(scope).transpose()?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let scope = match given {
        Some(scope) => scope,
        None => match this_machine(&status) {
            Some(machine) => Scope::Machine(machine.clone()),
            None => return finish(env, &murmur_proto::Reply::Done, NO_SESSION),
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
        env.print_json(&serde_json::json!({ "policies": policies }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if status.session.is_none() {
        NO_SESSION.into()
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
    table(look, &columns, &rows)
        + &look.hint("Change it with `murmur policy set <policy> <machine or agent@machine>`.")
}
