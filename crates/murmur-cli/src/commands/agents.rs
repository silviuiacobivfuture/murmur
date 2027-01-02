//! `murmur agents`.

use murmur_core::{Address, Line, NameCheck, Named, Policy, Verdict};
use murmur_proto::{
    AgentInfo, ArrangeAsk, Cause, ClaudeScreen, ContextUse, MachineInfo, NoAnswer, Request, Status,
    Tune,
};

use super::{
    NO_ROOM, Outcome, drive, finish, leading, memory, servers, starting, subagents, there, usage,
    when_back,
};
use crate::{
    Env,
    args::Agents,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone, agent_state},
    table::{Cell, cell, column, state_cell, table},
    text::clean,
};

pub fn no_agents(status: &Status) -> String {
    let join = super::join_command(status);
    format!(
        "No agents yet. `murmur agents start` starts one. To add a Claude that is open, run \
         `murmur room agents`, or type {join} in it."
    )
}

pub async fn run(env: &mut Env, command: Option<Agents>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let command = match command {
        Some(Agents::AllowStart(args)) => {
            let is_plain = args.on.is_none() && args.folders.is_empty() && !args.any_folder;
            return match is_plain {
                true => leading::allow_start(env, &mut daemon, &status, args.allowed).await,
                false => starting::allow(env, &mut daemon, &status, args).await,
            };
        }
        Some(Agents::Start(args)) => {
            return starting::start(env, &mut daemon, &status, args).await;
        }
        Some(Agents::Stop(args)) => return starting::stop(env, &mut daemon, args).await,
        Some(Agents::Resume(args)) => return starting::resume(env, &mut daemon, args).await,
        Some(Agents::Window { agent }) => {
            return starting::window(env, &mut daemon, &agent).await;
        }
        Some(Agents::Model(args)) => return drive::model(env, &mut daemon, args).await,
        Some(Agents::Commands { agent, part }) => {
            return drive::commands(env, &mut daemon, &agent, part.as_deref()).await;
        }
        Some(Agents::Run(args)) => return drive::run(env, &mut daemon, &status, args).await,
        Some(Agents::Compact(args)) => return usage::compact(env, &mut daemon, args).await,
        Some(Agents::Clear(args)) => return usage::clear(env, &mut daemon, args).await,
        Some(Agents::Usage { agent }) => {
            let of = (&agent.parse()?, ClaudeScreen::Usage);
            return usage::show(env, &mut daemon, &status, of).await;
        }
        Some(Agents::Status { agent }) => {
            let of = (&agent.parse()?, ClaudeScreen::Status);
            return usage::show(env, &mut daemon, &status, of).await;
        }
        Some(Agents::Mcp(args)) => return servers::run(env, &mut daemon, args).await,
        Some(Agents::Memory(args)) => return memory::run(env, &mut daemon, args).await,
        Some(Agents::Skills(args)) => return memory::skills(env, &mut daemon, args).await,
        Some(Agents::Folders(args)) => {
            return starting::places(env, &mut daemon, &status, args).await;
        }
        Some(Agents::Move { agent, room }) => {
            let agent: Address = agent.parse()?;
            there::set(env, Some(agent.machine.to_string())).await?;
            let done = format!("{agent} is in the room {room} of {} now.", agent.machine);
            let ask = ArrangeAsk::MoveAgent {
                agent: agent.agent,
                to: room,
            };
            let reply = daemon.perform(env, &Request::Arrange(ask)).await?;
            return finish(env, &reply, &done);
        }
        command => command,
    };
    if let Some(Agents::Remove { agent, yes }) = command {
        let agent: Address = agent.parse()?;
        if !yes.yes {
            env.note("It gets no more messages until /murmur is run in that Claude session again.");
        }
        env.confirm(&format!("Remove {agent} from the room?"), yes.yes)?;
        let done = format!("Removed {agent}.{}", when_back(&status, &agent.machine));
        let request = Request::DismissAgent { agent, next: None };
        let reply = daemon.perform(env, &request).await?;
        return finish(env, &reply, &done);
    }
    if let Some(Agents::Rename { agent, name }) = command {
        return rename(env, &mut daemon, &status, &agent, &name).await;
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
    let text = if status.room.is_none() {
        NO_ROOM.into()
    } else {
        view(&look, &status) + &subagents::view(&look, &status)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

async fn rename(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    agent: &str,
    name: &str,
) -> Outcome {
    let agent: Address = agent.parse()?;
    let machine = status.machines.iter().find(|one| one.name == agent.machine);
    let taken = machine.map_or(Vec::new(), |machine| {
        machine.agents.iter().map(|one| one.name.clone()).collect()
    });
    let check = NameCheck::new(Named::Agent)
        .taken(&taken)
        .now(&agent.agent)
        .leads(status.lead.as_ref() == Some(&agent));
    let name = check.check(name)?;
    let mut done = format!("{agent} is called {name}@{} now.", agent.machine);
    done += " Its settings, project and messages stay.";
    done += &when_back(status, &agent.machine);
    let request = Request::Arrange(ArrangeAsk::RenameAgent {
        agent,
        name: Some(name),
    });
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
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
                    "lead": is_lead(status, machine, agent),
                    "subagents": subagents::running(machine, agent),
                    "ended_subagents": subagents::ended(machine, agent),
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
            let role = if is_lead(status, machine, agent) {
                " (lead)"
            } else {
                ""
            };
            vec![
                cell(Tone::Strong, title(agent)),
                format!("{}@{}{role}", agent.name, machine.name).into(),
                state_cell(state),
                cell(Tone::Quiet, look.since(agent.since)),
                doing(machine, agent).into(),
                tuned(machine, agent)
                    .map_or_else(String::new, drive::words)
                    .into(),
                filled(status, machine, agent),
                policy_text(&reach(status, machine, agent)).into(),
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
        column("MODEL").optional(6),
        column("CONTEXT").optional(7),
        column("POLICY").optional(4),
        column("FOLDER").flexible().optional(5),
    ];
    table(look, &columns, &rows) + &no_answers(look, status)
}

/// Agents that do not answer. Without those that are only closed and that nobody waits for,
/// since their state says it.
pub fn silent(status: &Status) -> impl Iterator<Item = &NoAnswer> {
    let is_told = |one: &&NoAnswer| {
        let is_usual = matches!(one.cause, Cause::Closed | Cause::Machine(_));
        one.over.is_none() && (!is_usual || !one.waits.is_empty())
    };
    status.no_answers.iter().filter(is_told)
}

fn no_answers(look: &Look, status: &Status) -> String {
    let line = |one: &NoAnswer| {
        let times = match one.times {
            1 => String::new(),
            times => format!(" ({times} times)"),
        };
        let since = match one.since {
            0 => String::new(),
            since => format!(", for {}", look.since(since)),
        };
        let more = [&one.means, &one.waiting(), &one.next].map(|text| clean(text));
        let more = more.iter().filter(|text| !text.is_empty());
        let more: Vec<_> = more.map(String::as_str).collect();
        let head = format!("! {}: {}{times}{since}", one.agent, clean(&one.what));
        let tone = if one.cause.is_fault() {
            Tone::Bad
        } else {
            Tone::Warn
        };
        format!(
            "{}\n{}",
            look.paint(tone, &head),
            look.hint(&more.join(" "))
        )
    };
    let lines: String = silent(status).map(line).collect();
    match lines.is_empty() {
        true => lines,
        false => format!("\n{lines}"),
    }
}

/// How full its context is, such as "82%, nearly full".
fn filled(status: &Status, machine: &MachineInfo, agent: &AgentInfo) -> Cell {
    let at = Address {
        agent: agent.name.clone(),
        machine: machine.name.clone(),
    };
    let percent = status.context_of(&at).and_then(ContextUse::percent);
    percent.map_or_else(
        || cell(Tone::Quiet, String::new()),
        |percent| cell(usage::tone(percent), usage::short(percent)),
    )
}

/// The model and the effort that it uses, if murmur knows them.
fn tuned<'a>(machine: &'a MachineInfo, agent: &AgentInfo) -> Option<&'a Tune> {
    let tuned = machine.facts.as_ref()?.tunes.get(&agent.name)?;
    Some(&tuned.tune).filter(|tune| !tune.is_empty())
}

/// Its activity, and the subagents that work for it, such as "2 Explore".
pub fn doing(machine: &MachineInfo, agent: &AgentInfo) -> String {
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for one in subagents::running(machine, agent) {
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

pub fn is_lead(status: &Status, machine: &MachineInfo, agent: &AgentInfo) -> bool {
    let chosen = status.lead.as_ref();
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

/// What counts for messages of other agents to this one.
pub fn reach(status: &Status, machine: &MachineInfo, agent: &AgentInfo) -> Verdict {
    let address = Address {
        agent: agent.name.clone(),
        machine: machine.name.clone(),
    };
    status.settings.reach(&address, agent.policy)
}

pub fn policy_text(verdict: &Verdict) -> String {
    let source = match verdict.because {
        Line::Agent => "",
        Line::Room => " (room)",
        Line::Machine => " (machine)",
        Line::Default | Line::Kept => " (default)",
    };
    policy_name(verdict.policy).to_owned() + source
}
