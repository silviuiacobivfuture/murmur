//! `murmur agents remove`. If the agent leads, the Human says who leads next.

use murmur_core::Address;
use murmur_proto::{AgentStatus, NewAgent, NextLead, Request, Status};

use super::{Outcome, finish, starting, when_back};
use crate::{CliError, Env, daemon::Daemon, daemon::this_machine, error::exit, prompt::Offer};

const FLAG: &str = "--next";

enum Next {
    Lead(NextLead),
    New,
}

pub async fn run(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    (agent, next, yes): (Address, Option<String>, bool),
) -> Outcome {
    let leads = status.lead.as_ref() == Some(&agent);
    if next.is_some() && !leads {
        return Err(CliError::Usage {
            message: format!("{agent} is not the lead, so nobody has to follow it"),
            fix: "leave out `--next`".into(),
        });
    }
    if !yes {
        env.note("It gets no more messages until /murmur is run in that Claude session again.");
    }
    env.confirm(&format!("Remove {agent} from the room?"), yes)?;
    let next = match next {
        Some(next) => Some(read(&next)?),
        None if leads && !yes && env.can_ask() && !env.json => Some(ask(env, status, &agent)?),
        None => None,
    };
    let (next, done) = match next {
        Some(Next::New) => {
            let code = start(env, daemon, status).await?;
            // It may have to wait for a yes, or its Claude did not come up.
            if code != exit::OK || daemon.status().await?.lead.as_ref() == Some(&agent) {
                env.note(&format!(
                    "{agent} stays in the room, since no new lead is there yet."
                ));
                return Ok(code);
            }
            (None, String::new())
        }
        Some(Next::Lead(NextLead::Agent(next))) => {
            let done = format!(" {next} is the lead of this room now.");
            (Some(NextLead::Agent(next)), done)
        }
        Some(Next::Lead(NextLead::Nobody)) => {
            let done = " Nobody leads this room for now. `murmur lead --start` starts a new lead.";
            (Some(NextLead::Nobody), done.into())
        }
        None if leads => {
            let done = " This room has no lead now. `murmur lead --start` starts a new one.";
            (None, done.into())
        }
        None => (None, String::new()),
    };
    let done = format!(
        "Removed {agent}.{}{done}",
        when_back(status, &agent.machine)
    );
    let request = Request::DismissAgent { agent, next };
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
}

fn read(next: &str) -> Result<Next, CliError> {
    Ok(match next {
        "new" => Next::New,
        "nobody" => Next::Lead(NextLead::Nobody),
        agent => Next::Lead(NextLead::Agent(agent.parse()?)),
    })
}

fn ask(env: &mut Env, status: &Status, old: &Address) -> Result<Next, CliError> {
    let own = status
        .machines
        .iter()
        .filter(|one| !one.is_foreign && one.online);
    let mut others: Vec<Address> = own
        .flat_map(|machine| {
            let there = machine.agents.iter();
            let there = there.filter(|agent| agent.status != AgentStatus::Offline);
            there.map(|agent| Address {
                agent: agent.name.clone(),
                machine: machine.name.clone(),
            })
        })
        .filter(|one| one != old)
        .collect();
    let mut offers: Vec<_> = others
        .iter()
        .map(|agent| Offer::new(agent.to_string(), "It leads from now on."))
        .collect();
    offers.push(Offer::new(
        "Start a new lead",
        "A new Claude starts on this machine and gets a summary of the open work.",
    ));
    offers.push(Offer::new(
        "Nobody for now",
        "Nobody gives out work in this room, and murmur asks no more.",
    ));
    let place = env.choose("It is the lead. Who leads next?", &offers, FLAG)?;
    Ok(match place.checked_sub(others.len()) {
        None => Next::Lead(NextLead::Agent(others.swap_remove(place))),
        Some(0) => Next::New,
        Some(_) => Next::Lead(NextLead::Nobody),
    })
}

async fn start(env: &mut Env, daemon: &mut Daemon, status: &Status) -> Outcome {
    let machine = this_machine(status).cloned();
    let machine = machine.ok_or(CliError::UnexpectedReply)?;
    let agent = NewAgent {
        window: true,
        lead: true,
        ..NewAgent::default()
    };
    env.note("The new lead gets a summary of the open work.");
    starting::begin(env, daemon, (machine, agent), None).await
}
