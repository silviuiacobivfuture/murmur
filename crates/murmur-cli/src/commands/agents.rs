//! `murmur agents`.

use murmur_core::{Address, Policy, PolicySource, Resolved};
use murmur_proto::{AgentInfo, MachineInfo, Request, Status, Subagent};

use super::{NO_SESSION, Outcome, finish, when_back};
use crate::{
    Env,
    args::Agents,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone, agent_state},
    table::{cell, column, state_cell, table},
    text::clean,
};

pub fn no_agents(status: &Status) -> String {
    let join = super::join_command(status);
    format!("No agents yet. Type {join} in a Claude Code session to add that session as an agent.")
}

pub async fn run(env: &mut Env, command: Option<Agents>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if let Some(Agents::Remove { agent, yes }) = command {
        let agent: Address = agent.parse()?;
        if !yes.yes {
            env.note("It gets no more messages until /murmur is run in that Claude session again.");
        }
        env.confirm(&format!("Remove {agent} from the session?"), yes.yes)?;
        let done = format!("Removed {agent}.{}", when_back(&status, &agent.machine));
        let reply = daemon
            .perform(env, &Request::DismissAgent { agent })
            .await?;
        return finish(env, &reply, &done);
    }
    if let Some(Agents::Orchestrator { agent }) = command {
        let agent: Address = agent.parse()?;
        let done = format!("{agent} is the orchestrator now. It coordinates the other agents.");
        let request = Request::SetOrchestrator { agent };
        let reply = daemon.perform(env, &request).await?;
        return finish(env, &reply, &done);
    }
    if let Some(Agents::Restart { agent, yes }) = command {
        let agent: Address = agent.parse()?;
        if !yes.yes {
            env.note("What it is doing now is interrupted. It then continues the conversation.");
        }
        env.confirm(&format!("Restart {agent}?"), yes.yes)?;
        let done = format!("Restarting {agent}.");
        let request = Request::RestartAgent { agent };
        let reply = daemon.perform(env, &request).await?;
        return finish(env, &reply, &done);
    }
    if env.json {
        env.print_json(&list(&status))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if status.session.is_none() {
        NO_SESSION.into()
    } else {
        view(&look, &status)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn list(status: &Status) -> serde_json::Value {
    let agents: Vec<_> = status
        .machines
        .iter()
        .flat_map(|machine| {
            machine.agents.iter().map(move |agent| {
                serde_json::json!({
                    "address": format!("{}@{}", agent.name, machine.name),
                    "machine_online": machine.online || machine.is_this,
                    "state": agent_state(machine, agent).1,
                    "orchestrator": is_orchestrator(status, machine, agent),
                    "subagents": subagents(machine, agent),
                    "agent": agent,
                })
            })
        })
        .collect();
    serde_json::json!({ "agents": agents })
}

pub fn view(look: &Look, status: &Status) -> String {
    let rows: Vec<_> = status
        .machines
        .iter()
        .flat_map(|machine| machine.agents.iter().map(move |agent| (machine, agent)))
        .map(|(machine, agent)| {
            let state = agent_state(machine, agent);
            let role = if is_orchestrator(status, machine, agent) {
                " (orchestrator)"
            } else {
                ""
            };
            vec![
                cell(Tone::Strong, title(agent)),
                format!("{}@{}{role}", agent.name, machine.name).into(),
                state_cell(state),
                cell(Tone::Quiet, look.since(agent.since)),
                doing(machine, agent).into(),
                policy_text(agent.policy).into(),
                cell(Tone::Quiet, folder(machine, &agent.folder)),
            ]
        })
        .collect();
    if rows.is_empty() {
        return look.hint(&no_agents(status));
    }
    let columns = [
        column("AGENT").flexible().optional(1),
        column("ADDRESS"),
        column("STATE"),
        column("FOR").optional(3),
        column("ACTIVITY").flexible().optional(2),
        column("POLICY").optional(4),
        column("FOLDER").flexible().optional(5),
    ];
    table(look, &columns, &rows)
}

fn subagents<'a>(machine: &'a MachineInfo, agent: &AgentInfo) -> &'a [Subagent] {
    let facts = machine.facts.as_ref();
    let all = facts.and_then(|facts| facts.subagents.get(&agent.name));
    all.map_or(&[], Vec::as_slice)
}

/// Its activity, and the subagents that work for it, such as "2 Explore".
pub fn doing(machine: &MachineInfo, agent: &AgentInfo) -> String {
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for one in subagents(machine, agent) {
        match kinds.iter_mut().find(|(kind, _)| *kind == one.kind) {
            Some((_, count)) => *count += 1,
            None => kinds.push((&one.kind, 1)),
        }
    }
    let activity = clean(&agent.activity);
    if kinds.is_empty() {
        return activity;
    }
    let kinds: Vec<_> = kinds
        .into_iter()
        .map(|(kind, count)| format!("{count} {}", clean(kind)))
        .collect();
    format!("[subagents: {}] {activity}", kinds.join(", "))
}

pub fn is_orchestrator(status: &Status, machine: &MachineInfo, agent: &AgentInfo) -> bool {
    let chosen = status.orchestrator.as_ref();
    chosen.is_some_and(|it| it.agent == agent.name && it.machine == machine.name)
}

/// The Claude session's own name, which can change while the agent runs.
pub fn title(agent: &AgentInfo) -> String {
    let title = clean(&agent.title);
    match title.trim() {
        "" => agent.name.to_string(),
        title => title.to_owned(),
    }
}

/// Shortens the home folder, which is only known for this machine.
pub fn folder(machine: &MachineInfo, folder: &str) -> String {
    let folder = clean(folder);
    let home = std::env::home_dir().unwrap_or_default();
    let home = home.to_string_lossy();
    match folder.strip_prefix(home.as_ref()) {
        Some(rest) if machine.is_this && !home.is_empty() && rest.starts_with(['/', '\\']) => {
            format!("~{rest}")
        }
        _ => folder,
    }
}

pub fn policy_name(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => "ask",
        Policy::Auto => "auto",
        Policy::Inbox => "inbox",
        Policy::Block => "block",
    }
}

pub fn policy_text(resolved: Resolved) -> String {
    let source = match resolved.source {
        PolicySource::Agent => "",
        PolicySource::Machine => " (machine)",
        PolicySource::Default => " (default)",
    };
    policy_name(resolved.policy).to_owned() + source
}
