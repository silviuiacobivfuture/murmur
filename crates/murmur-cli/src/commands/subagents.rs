//! The subagents in `murmur agents`, and `murmur send --to-subagent`.

use murmur_core::{Address, Recipient};
use murmur_proto::{
    AgentInfo, Delivery, EndedSubagent, MachineInfo, Reply, Request, Sent, Status, Subagent,
    SubagentAsk, SubagentEnd,
};

use super::{Outcome, send, show_state};
use crate::{
    CliError, Env, args,
    daemon::Daemon,
    error::exit,
    look::{Look, State, Tone, delivery_state},
    refused::Refused,
    table::{cell, column, state_cell, table},
    text::clean,
};

pub fn running<'a>(machine: &'a MachineInfo, agent: &AgentInfo) -> &'a [Subagent] {
    let facts = machine.facts.as_ref();
    let all = facts.and_then(|facts| facts.subagents.get(&agent.name));
    all.map_or(&[], Vec::as_slice)
}

/// Those that ended a short time ago.
pub fn ended<'a>(machine: &'a MachineInfo, agent: &AgentInfo) -> &'a [EndedSubagent] {
    let facts = machine.facts.as_ref();
    let all = facts.and_then(|facts| facts.ended_subagents.get(&agent.name));
    all.map_or(&[], Vec::as_slice)
}

/// A table for each agent that has some. Empty if none has.
pub fn view(look: &Look, status: &Status) -> String {
    let mut text = String::new();
    for machine in &status.machines {
        for agent in &machine.agents {
            let (running, ended) = (running(machine, agent), ended(machine, agent));
            if running.is_empty() && ended.is_empty() {
                continue;
            }
            let title = format!("Subagents of {}@{}", agent.name, machine.name);
            text += &format!("\n{}\n", look.paint(Tone::Strong, &title));
            text += &list(look, running, ended);
        }
    }
    text
}

fn list(look: &Look, running: &[Subagent], ended: &[EndedSubagent]) -> String {
    let columns = [
        column("KIND"),
        column("ID"),
        column("STATE"),
        column("FOR").optional(2),
        column("TASK").flexible().optional(1),
        column("NOW").flexible().optional(3),
    ];
    let works = running.iter().map(|one| {
        vec![
            cell(Tone::Strong, clean(&one.kind)),
            clean(&one.id).into(),
            state_cell(("●", "working", Tone::Good)),
            cell(Tone::Quiet, look.since(one.since)),
            clean(&one.task).into(),
            clean(&one.doing).into(),
        ]
    });
    let over = ended.iter().rev().map(|one| {
        vec![
            cell(Tone::Quiet, clean(&one.kind)),
            clean(&one.id).into(),
            state_cell(end(one.how)),
            cell(Tone::Quiet, look.since(one.at)),
            clean(&one.task).into(),
            cell(Tone::Quiet, clean(&one.said)),
        ]
    });
    table(look, &columns, &works.chain(over).collect::<Vec<_>>())
}

fn end(how: SubagentEnd) -> State {
    match how {
        SubagentEnd::Done => ("✓", "done", Tone::Quiet),
        SubagentEnd::Failed => ("✗", "stopped by an error", Tone::Bad),
        SubagentEnd::WithClaude => ("✗", "ended with its Claude", Tone::Warn),
    }
}

/// How far a message to a subagent got.
pub fn state(state: Delivery) -> State {
    match state {
        Delivery::Received | Delivery::Ready | Delivery::AwaitingApproval => {
            ("○", "waiting", Tone::Plain)
        }
        Delivery::Expired => ("✗", "ended before it arrived", Tone::Bad),
        Delivery::Queued | Delivery::Delivered | Delivery::Rejected => delivery_state(state),
    }
}

/// The one that was meant. If none fits, the daemon says why.
fn find(status: &Status, agent: &Address, typed: &str) -> Result<String, CliError> {
    let machine = status.machines.iter().find(|one| one.name == agent.machine);
    let facts = machine.and_then(|machine| machine.facts.as_ref());
    let running = facts.and_then(|facts| facts.subagents.get(&agent.agent));
    let ended = facts.and_then(|facts| facts.ended_subagents.get(&agent.agent));
    let running = running
        .into_iter()
        .flatten()
        .map(|one| (&one.id, &one.kind));
    let ended = ended.into_iter().flatten().map(|one| (&one.id, &one.kind));
    let kind = typed.to_lowercase();
    let is_meant = |(id, name): &(&String, &String)| {
        !typed.is_empty() && (id.starts_with(typed) || name.to_lowercase().starts_with(&kind))
    };
    for all in [running.collect::<Vec<_>>(), ended.collect()] {
        if let Some((id, _)) = all.iter().find(|(id, _)| *id == typed) {
            return Ok((*id).clone());
        }
        let mut found = all.into_iter().filter(is_meant);
        match (found.next(), found.next()) {
            (Some((id, _)), None) => return Ok(id.clone()),
            (Some(_), Some(_)) => {
                return Err(CliError::Usage {
                    message: format!("more than one subagent of {agent} fits {typed:?}"),
                    fix: "copy the ID from `murmur agents`".into(),
                });
            }
            (None, _) => {}
        }
    }
    Ok(typed.to_owned())
}

/// `murmur send --to-subagent`.
pub async fn tell(env: &mut Env, args: &args::Send, typed: &str) -> Outcome {
    if env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let agent: Address = match args.to.parse::<Recipient>()? {
        Recipient::Agent(agent) => agent,
        Recipient::Group(_) => {
            return Err(CliError::Usage {
                message: "a subagent belongs to one agent".into(),
                fix: "name that agent, such as api@laptop".into(),
            });
        }
    };
    let mut daemon = Daemon::connect(env).await?;
    let subagent = find(&daemon.status().await?, &agent, typed)?;
    let text = match &args.text {
        Some(text) if text != "-" => text.clone(),
        _ => env.read_text()?,
    };
    if text.trim().is_empty() {
        return Err(CliError::NothingToSend);
    }
    let through = args.aside.through_agent;
    let request = Request::Subagents(SubagentAsk::Tell {
        agent,
        subagent,
        text,
        through,
    });
    if through {
        return send::deliver(env, &mut daemon, &request).await;
    }
    let mut messages = match daemon.request(env, &request).await? {
        Reply::Sent { messages } => messages,
        waits @ Reply::ChangeWaits { .. } => return super::finish(env, &waits, ""),
        _ => return Err(CliError::UnexpectedReply),
    };
    let away = send::settle(&mut daemon, &mut messages).await;
    let has_failed = |sent: &Sent| matches!(sent.state, Delivery::Rejected | Delivery::Expired);
    let code = match messages.iter().any(has_failed) {
        true => exit::FAILED,
        false => exit::OK,
    };
    if env.json {
        env.print_json(&Reply::Sent { messages })?;
        return Ok(code);
    }
    let lines = messages.iter().map(|sent| {
        let is_away = away.contains(&sent.to.machine);
        let shown = show_state(env, state(sent.state));
        format!("{shown}  {}", meaning(sent, is_away))
    });
    let lines: Vec<_> = lines.collect();
    env.print(&lines.join("\n"))?;
    Ok(code)
}

fn meaning(sent: &Sent, is_away: bool) -> String {
    let machine = &sent.to.machine;
    match sent.state {
        Delivery::Queued if is_away => format!(
            "{machine} is not connected, or has another version. The subagent gets it only if it \
             still works then"
        ),
        Delivery::Queued => {
            format!("{machine} has not confirmed it yet; `murmur history` shows when it has")
        }
        Delivery::Received | Delivery::Ready | Delivery::AwaitingApproval => {
            "the subagent gets it after its next tool, or before it ends".into()
        }
        Delivery::Delivered => "the subagent has it".into(),
        Delivery::Rejected => format!("the receive policy of {} blocks messages", sent.to),
        Delivery::Expired => {
            "send it again with `--through-agent`; the agent can wake the subagent".into()
        }
    }
}
