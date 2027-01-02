//! `murmur limit`: how much agents do without the Human. An agent can only look.

use murmur_core::Address;
use murmur_proto::{
    AtLimit, LimitAsk, LimitFacts, LimitKind, LimitOf, NamedRule, Request, Status, WorkLimits,
};

use super::{NO_ROOM, Outcome, changes::by_hand, finish};
use crate::{
    CliError, Env,
    args::{LimitPlace, Limits},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::indent,
};

pub async fn run(env: &mut Env, command: Option<Limits>) -> Outcome {
    match command.unwrap_or(Limits::List) {
        Limits::List => list(env).await,
        Limits::Set { place, words } => {
            if words.is_empty() {
                return Err(CliError::Usage {
                    message: "no limit was named".into(),
                    fix: "add one, such as `--minutes 60`. `murmur limit set --help` lists them"
                        .into(),
                });
            }
            set(env, &place, |limits| words.on(limits)).await
        }
        Limits::Clear { place } => set(env, &place, |_| WorkLimits::default()).await,
        Limits::GoOn { agent } => go_on(env, &agent).await,
    }
}

fn of(place: &LimitPlace) -> Result<LimitOf<Address>, CliError> {
    Ok(match &place.agent {
        Some(agent) => LimitOf::Agent(agent.parse()?),
        None if place.all_rooms => LimitOf::All,
        None => LimitOf::Room,
    })
}

async fn set(
    env: &mut Env,
    place: &LimitPlace,
    change: impl FnOnce(WorkLimits) -> WorkLimits,
) -> Outcome {
    by_hand(env)?;
    let of = of(place)?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &murmur_proto::Reply::Done, NO_ROOM);
    }
    let rows = &status.settings.limits;
    let held = rows.iter().find(|row| row.of == of);
    let limits = change(held.map(|row| row.limits).unwrap_or_default());
    let lines = limits.lines();
    let done = match lines.is_empty() {
        true => format!("Nothing is limited here any more for {}.", of.words()),
        false => format!("For {} now: {}.", of.words(), lines.join(", ")),
    };
    daemon.unlock(env, &status).await?;
    let ask = Request::Limits(LimitAsk::Set { of, limits });
    let reply = daemon.perform(env, &ask).await?;
    finish(env, &reply, &done)
}

async fn go_on(env: &mut Env, agent: &str) -> Outcome {
    by_hand(env)?;
    let agent: Address = agent.parse()?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let found = reached(&status).into_iter().find(|(one, _)| *one == agent);
    // The daemon says why there is none.
    let limit = found
        .as_ref()
        .map_or(LimitKind::Minutes, |(_, at)| at.limit);
    let once = found.as_ref().map_or("", |(_, at)| at.once());
    let done = format!("{agent} goes on. {once}");
    daemon.unlock(env, &status).await?;
    let ask = Request::Limits(LimitAsk::GoOn { agent, limit });
    let reply = daemon.perform(env, &ask).await?;
    finish(env, &reply, &done)
}

/// What the machines say of each agent for which a limit counts.
fn facts(status: &Status) -> impl Iterator<Item = (Address, &LimitFacts)> {
    status.machines.iter().flat_map(|machine| {
        let limits = machine.facts.iter().flat_map(|facts| &facts.limits);
        limits.map(|(agent, facts)| {
            let agent = Address {
                agent: agent.clone(),
                machine: machine.name.clone(),
            };
            (agent, facts)
        })
    })
}

pub fn reached(status: &Status) -> Vec<(Address, &AtLimit)> {
    facts(status)
        .filter_map(|(agent, facts)| Some((agent, facts.reached.as_ref()?)))
        .collect()
}

/// Agents that wait at a limit, each with what to do. Also part of `murmur status`.
pub fn waiting(look: &Look, status: &Status) -> String {
    let card = |(agent, at): (Address, &AtLimit)| {
        let what = format!("? {}", at.what(&agent.to_string()));
        let since = format!("Since {}. {}", look.time(at.since), at.next());
        let once = format!("`murmur limit go-on {agent}`  {}", at.once());
        look.paint(Tone::Warn, indent(&what, 0, look.width).trim_end())
            + "\n"
            + &indent(&since, 2, look.width)
            + &indent(&once, 2, look.width)
    };
    reached(status).into_iter().map(card).collect()
}

async fn list(env: &mut Env) -> Outcome {
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        let agents: Vec<_> = facts(&status)
            .map(|(agent, facts)| serde_json::json!({ "agent": agent, "limits": facts }))
            .collect();
        let limits = &status.settings.limits;
        env.print_json(&serde_json::json!({ "limits": limits, "agents": agents }))?;
        return Ok(exit::OK);
    }
    let text = match status.room {
        Some(_) => shown(&env.look(), &status),
        None => NO_ROOM.into(),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn shown(look: &Look, status: &Status) -> String {
    let rows = &status.settings.limits;
    if rows.is_empty() {
        return "No limit. Your agents work as long as they have work.\n".to_owned()
            + &look.hint("Set one with `murmur limit set --minutes 60`.");
    }
    let mut text = waiting(look, status);
    for row in rows {
        text += &look.heading(&format!("For {}", row.of.words()));
        for line in row.limits.lines() {
            text += &indent(&line, 2, look.width);
        }
    }
    let mut counts = String::new();
    for (agent, facts) in facts(status) {
        let used = LimitKind::ALL.into_iter().filter_map(|kind| {
            let used = facts.used.of(kind)?;
            (used > 0 || !kind.is_usage()).then(|| kind.amount(used))
        });
        let used: Vec<_> = used.collect();
        counts += &indent(&format!("{agent}: {}", used.join(", ")), 2, look.width);
    }
    if !counts.is_empty() {
        text += &(look.heading("Used since your last word") + &counts);
    }
    text + &look.hint(
        "The limit of an agent counts before that of the room, and that of the room before that \
         of all rooms.",
    )
}

/// Rules that end by themselves, for `murmur policy`.
pub fn rules(look: &Look, rules: &[NamedRule]) -> String {
    if rules.is_empty() {
        return String::new();
    }
    let mut text = look.heading("These end by themselves");
    for rule in rules {
        let when = match rule.at {
            Some(at) => format!("Ends {}.", look.time(at)),
            None => format!("It {}.", rule.ends.words(|at| look.time(at))),
        };
        text += &indent(&format!("{} {when}", rule.what()), 2, look.width);
    }
    text + &look.hint("Set the policy again without an end to keep it.")
}
