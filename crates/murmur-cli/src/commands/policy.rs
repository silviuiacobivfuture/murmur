//! `murmur policy`: for agents and machines anywhere in the room.

use jiff::{
    Timestamp,
    civil::{DateTime, Time},
    tz::TimeZone,
};
use murmur_core::{Address, EVERYBODY, Line, Policy, Verdict};
use murmur_proto::{
    AgentInfo, ApprovalOf, Change, MachineInfo, Reply, Request, RoomAsk, Scope, Status,
};

use super::{
    NO_ROOM, Outcome,
    agents::{no_agents, policy_name, reach, title},
    changes, finish, limits, when_back,
};
use crate::{
    CliError, Env,
    args::{self, Asker, End, Target},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    table::{cell, column, table},
    text::{clean, indent},
};

pub async fn run(env: &mut Env, command: Option<args::Policy>) -> Outcome {
    match command.unwrap_or(args::Policy::List) {
        args::Policy::List => list(env).await,
        args::Policy::Set {
            policy,
            target,
            end,
            asker,
        } => set(env, &target, Some(policy.parse()?), &end, &asker).await,
        args::Policy::Clear { target, asker } => {
            set(env, &target, None, &End::default(), &asker).await
        }
        args::Policy::Include { agent, asker } => include(env, &agent, &asker).await,
        args::Policy::Why { agent, from } => why(env, &agent, &from).await,
    }
}

/// Such as "18:30", which is the next one, or "2027-01-05 18:30".
fn moment(typed: &str, now: u64, zone: &TimeZone) -> Result<u64, CliError> {
    let wrong = || CliError::Usage {
        message: format!("{} is not a time", clean(typed)),
        fix: "write it as 18:30, or as \"2027-01-05 18:30\"".into(),
    };
    let now = i64::try_from(now)
        .ok()
        .and_then(|now| Timestamp::from_millisecond(now).ok());
    let now = now.ok_or_else(wrong)?.to_zoned_datetime(zone.clone());
    let typed = typed.trim();
    let time = match typed.parse::<Time>() {
        // Today, or tomorrow if that is over.
        Ok(time) if typed.len() <= "18:30:00".len() => {
            let days = [Ok(now.date()), now.date().tomorrow()];
            let mut times = days.into_iter().flatten().map(|day| day.to_datetime(time));
            times
                .find(|time| *time > now.datetime())
                .ok_or_else(wrong)?
        }
        _ => typed.parse::<DateTime>().map_err(|_| wrong())?,
    };
    let time = time.to_zoned_datetime(zone.clone()).map_err(|_| wrong())?;
    u64::try_from(time.timestamp().as_millisecond()).map_err(|_| wrong())
}

async fn set(
    env: &mut Env,
    target: &Target,
    policy: Option<Policy>,
    end: &End,
    asker: &Asker,
) -> Outcome {
    let look = env.look();
    let ends = end.ends(|typed| moment(typed, look.now(), &env.zone))?;
    let given = target.target.as_deref();
    let group = given.and_then(|given| given.strip_prefix('@'));
    if group.is_none() && asker.by.is_none() && ends.is_none() {
        return change(env, target, policy).await;
    }
    if let Some(other) = group.filter(|name| *name != EVERYBODY) {
        return Err(CliError::Usage {
            message: format!("a policy cannot be set for @{}", clean(other)),
            fix: "use @all for all agents of the room, or name one agent as agent@machine".into(),
        });
    }
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let of = match given {
        Some(_) if group.is_some() => ApprovalOf::Room,
        Some(given) => match scope(given)? {
            Scope::Agent(agent) => ApprovalOf::Agent(agent),
            Scope::Machine(machine) => ApprovalOf::Machine(machine),
        },
        None => match this_machine(&status) {
            Some(machine) => ApprovalOf::Machine(machine.clone()),
            None => return finish(env, &Reply::Done, NO_ROOM),
        },
    };
    let whom = match &of {
        ApprovalOf::Machine(machine) => format!("for agents on {machine}"),
        ApprovalOf::Agent(agent) => format!("for {agent}"),
        ApprovalOf::Room => "between the agents of the room".into(),
    };
    let mut done = match policy {
        Some(policy) => format!(
            "Messages {whom} are now set to {}: {}.",
            policy_name(policy),
            effect(policy)
        ),
        None => format!("Messages {whom} have no setting of their own any more."),
    };
    let change = match (policy, ends) {
        (Some(policy), Some(ends)) => {
            let when = ends.words(|at| look.time(at));
            done += &format!(" This {when}. Then the setting from before counts again.");
            Change::Timed {
                of,
                policy,
                ends,
                before: None,
            }
        }
        _ => Change::Approval { of, policy },
    };
    changes::propose(env, &mut daemon, &status, change, asker, &done).await
}

/// An agent that came after the Human's yes to the policy of the room.
async fn include(env: &mut Env, agent: &str, asker: &Asker) -> Outcome {
    let agent: Address = agent.parse()?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let done = format!("The policy of the room counts for {agent} now.");
    let change = Change::Include {
        agent,
        settings: Vec::new(),
    };
    changes::propose(env, &mut daemon, &status, change, asker, &done).await
}

async fn why(env: &mut Env, agent: &str, from: &str) -> Outcome {
    let (from, to): (Address, Address) = (from.parse()?, agent.parse()?);
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Room(RoomAsk::Why {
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
        Line::Agent => format!("{to} has a setting of its own"),
        Line::Room => "the room has a setting for messages between its agents".into(),
        Line::Machine => format!("{} has a setting for all of its agents", to.machine),
        Line::Kept => format!(
            "of a stricter setting from before murmur 0.5. It ends once you set a policy for {to} \
             or for @all"
        ),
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

/// For a machine or an agent.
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
                    "policy": agent.policy,
                    "counts": reach(&status, machine, agent) })
            })
            .collect();
        let (room, timed) = (status.settings.approval, &status.settings.timed);
        let all = serde_json::json!({ "policies": policies, "room": room, "timed": timed });
        env.print_json(&all)?;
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
            let counts = reach(status, machine, agent);
            let source = match counts.because {
                Line::Agent => "the agent",
                Line::Room => "the room",
                Line::Machine => "its machine",
                Line::Default | Line::Kept => "default",
            };
            vec![
                cell(Tone::Strong, title(agent)),
                format!("{}@{}", agent.name, machine.name).into(),
                policy_name(counts.policy).into(),
                source.into(),
                cell(Tone::Quiet, effect(counts.policy)),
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
    text += &room_line(look, status);
    text += &limits::rules(look, &status.settings.timed);
    text + &look.hint(
        "Change it with `murmur policy set <policy> <machine, agent@machine or @all>`. \
         `murmur policy why <agent@machine> --from <agent@machine>` shows which one counts.",
    )
}

/// What the room says about messages between its agents, if it does.
fn room_line(look: &Look, status: &Status) -> String {
    let settings = &status.settings;
    let Some(policy) = settings.approval else {
        return String::new();
    };
    let mut line = format!("Between all agents of the room: {}.", policy_name(policy));
    let later = settings.agents.iter().filter(|one| !one.counts);
    let later: Vec<_> = later.map(|one| one.agent.to_string()).collect();
    if !later.is_empty() {
        line += &format!(
            " It does not count yet for {}, since you said yes before. `murmur policy include \
             <agent@machine>` changes that.",
            later.join(", ")
        );
    }
    format!("\n{}", indent(&line, 0, look.width))
}
