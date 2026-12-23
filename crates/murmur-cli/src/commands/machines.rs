//! `murmur machines`.

use murmur_core::Label;
use murmur_proto::{Request, Status};

use super::{NO_SESSION, Outcome, finish};
use crate::{
    Env,
    args::Machines,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone, machine_state},
    table::{cell, column, state_cell, table},
    text::count,
};

pub async fn run(env: &mut Env, command: Option<Machines>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command.unwrap_or(Machines::List) {
        Machines::List => {
            let status = daemon.status().await?;
            if env.json {
                env.print_json(&serde_json::json!({ "machines": status.machines }))?;
                return Ok(exit::OK);
            }
            let text = if status.session.is_none() {
                NO_SESSION.into()
            } else {
                view(&env.look(), &status)
            };
            env.print(&text)?;
            Ok(exit::OK)
        }
        Machines::Rename { machine, name } => {
            let (machine, name): (Label, Label) = (machine.parse()?, name.parse()?);
            let done = format!("{machine} is now called {name}. Its agents are agent@{name}.");
            let request = Request::RenameMachine { machine, name };
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &done)
        }
        Machines::Remove { machine, yes } => {
            let machine: Label = machine.parse()?;
            if !yes.yes {
                env.note(&format!(
                    "{machine} keeps what it already received, and must join again to come back."
                ));
            }
            env.confirm(&format!("Remove {machine} from the session?"), yes.yes)?;
            let request = Request::RemoveMachine {
                machine: machine.clone(),
            };
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &format!("Removed {machine}."))
        }
    }
}

pub fn view(look: &Look, status: &Status) -> String {
    let rows: Vec<_> = status
        .machines
        .iter()
        .map(|machine| {
            let delay = machine.round_trip_micros.filter(|_| machine.online);
            vec![
                cell(Tone::Strong, machine.name.as_str()),
                state_cell(machine_state(machine)),
                count(machine.agents.len(), "agent", "agents").into(),
                cell(Tone::Quiet, delay.map_or(String::new(), round_trip)),
                match machine.queued {
                    0 => "".into(),
                    waiting => cell(Tone::Warn, format!("{waiting} queued")),
                },
            ]
        })
        .collect();
    let columns = [
        column("MACHINE"),
        column("STATE"),
        column("AGENTS").optional(2),
        column("DELAY").optional(3),
        column("MESSAGES").optional(1),
    ];
    table(look, &columns, &rows)
}

fn round_trip(micros: u64) -> String {
    match micros {
        0..1000 => "under 1 ms".into(),
        _ => format!("{} ms", micros / 1000),
    }
}
