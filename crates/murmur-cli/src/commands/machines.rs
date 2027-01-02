//! `murmur machines`.

use murmur_core::{Label, Named, check_name};
use murmur_proto::{MachineInfo, Reply, Request, Status, Update};

use super::{
    NO_ROOM, Outcome, backup, finish, gauges, moved, password, permits, settings, versions,
};
use crate::{
    Env,
    args::Machines,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone, machine_state},
    refused::Refused,
    table::{Cell, cell, column, state_cell, table},
    text::{clean, count},
};

pub async fn run(env: &mut Env, command: Option<Machines>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command.unwrap_or(Machines::List) {
        Machines::List => {
            let status = daemon.status().await?;
            if env.json {
                let versions = &status.versions;
                env.print_json(
                    &serde_json::json!({ "machines": status.machines, "versions": versions }),
                )?;
                return Ok(exit::OK);
            }
            let text = if status.room.is_none() {
                NO_ROOM.into()
            } else {
                let look = env.look();
                let mut text = view(&look, &status);
                if let Some(differ) = &status.versions {
                    let title = look.heading(&versions::title(differ));
                    text += &format!("\n{title}{}", versions::view(&look, differ));
                }
                text + &moved::view(&look, &status)
            };
            env.print(&text)?;
            Ok(exit::OK)
        }
        Machines::Show { machine, live } => gauges::show(env, &mut daemon, machine, live).await,
        Machines::Disk(args) => gauges::disk(env, &mut daemon, args).await,
        Machines::Warnings(args) => gauges::warnings(env, &mut daemon, args).await,
        Machines::Allow(args) => permits::run(env, &mut daemon, args).await,
        Machines::AllowControl(args) => settings::allow(env, &mut daemon, args).await,
        Machines::Waiting { take_back } => settings::waiting(env, &mut daemon, take_back).await,
        Machines::Rename { machine, name } => {
            let machine: Label = machine.parse()?;
            let name = check_name(Named::Machine, &name)?;
            let done = format!("{machine} is now called {name}. Its agents are agent@{name}.");
            let request = Request::RenameMachine { machine, name };
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &done)
        }
        Machines::Lost { machine, yes } => {
            backup::lost(env, &mut daemon, machine.parse()?, yes.yes).await
        }
        Machines::Remove {
            machine,
            everywhere: true,
            stolen,
            yes,
        } => password::remove_machine(env, &mut daemon, (machine.parse()?, stolen), yes.yes).await,
        Machines::Remove { machine, yes, .. } => {
            let machine: Label = machine.parse()?;
            if !yes.yes {
                env.note(&format!(
                    "{machine} keeps what it already received, and must join again to come back."
                ));
            }
            env.confirm(&format!("Remove {machine} from the room?"), yes.yes)?;
            let request = Request::RemoveMachine {
                machine: machine.clone(),
            };
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &format!("Removed {machine}."))
        }
    }
}

/// Asks machines to install the newest release. All of them if none is named.
pub async fn update(env: &mut Env, machines: &[String]) -> Outcome {
    // Agents could run this as well.
    if env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let machines: Vec<Label> = machines
        .iter()
        .map(|name| name.parse())
        .collect::<Result<_, _>>()?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let request = Request::Update {
        machines: machines.clone(),
    };
    let reply = daemon.perform(env, &request).await?;
    if matches!(reply, Reply::ChangeWaits { .. }) {
        return finish(env, &reply, "");
    }
    let is_wanted = |name: &Label| machines.is_empty() || machines.contains(name);
    let mut lines = Vec::new();
    for machine in status.machines.iter().filter(|m| is_wanted(&m.name)) {
        let name = &machine.name;
        lines.push(match (&machine.facts, machine.online) {
            (_, false) => format!("{name} is offline, and updates when it is back."),
            (None, true) => {
                format!("{name} is too old for this. Run `murmur update` there once, by hand.")
            }
            (Some(facts), true) => {
                let version = clean(&facts.version);
                format!("{name} runs {version} and looks for a newer version now.")
            }
        });
    }
    lines.push("Each machine then brings the rest in order by itself: its keys, the plugin of Claude Code and \
         what runs on its desktop. `murmur machines` shows how it goes and what waits for you.".into());
    env.print(&lines.join("\n"))?;
    Ok(exit::OK)
}

pub fn view(look: &Look, status: &Status) -> String {
    let rows: Vec<_> = status
        .machines
        .iter()
        .map(|machine| {
            let delay = machine.round_trip_micros.filter(|_| machine.online);
            vec![
                cell(Tone::Strong, machine.name.as_str()),
                match (&machine.human, machine.is_foreign) {
                    (_, false) => cell(Tone::Quiet, "you"),
                    (Some(human), true) => cell(Tone::Warn, human.as_str()),
                    (None, true) => cell(Tone::Warn, "the owner"),
                },
                state_cell(machine_state(machine)),
                version(machine),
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
        column("HUMAN"),
        column("STATE"),
        column("VERSION").optional(4),
        column("AGENTS").optional(2),
        column("DELAY").optional(3),
        column("QUEUED").optional(1),
    ];
    if status.humans.len() > 1 {
        return table(look, &columns, &rows);
    }
    // One Human owns everything, so there is nothing to tell apart.
    let without = |mut row: Vec<Cell>| {
        row.remove(1);
        row
    };
    let rows: Vec<_> = rows.into_iter().map(without).collect();
    let [machine, _, rest @ ..] = columns;
    let columns: Vec<_> = [machine].into_iter().chain(rest).collect();
    table(look, &columns, &rows)
}

/// Its version, and what became of an update.
fn version(machine: &MachineInfo) -> Cell {
    let Some(facts) = &machine.facts else {
        return match machine.online {
            true => cell(Tone::Warn, "0.1.1 or older"),
            false => "".into(),
        };
    };
    let version = clean(&facts.version);
    match &facts.update {
        Some(Update::Running) => cell(Tone::Warn, format!("{version}, updating")),
        Some(Update::Failed(failure)) => cell(
            Tone::Bad,
            format!("{version}, update failed: {}", clean(&failure.message)),
        ),
        Some(Update::Current) | None => cell(Tone::Quiet, version),
    }
}

fn round_trip(micros: u64) -> String {
    match micros {
        0..1000 => "under 1 ms".into(),
        _ => format!("{} ms", micros / 1000),
    }
}
