//! `murmur net`: the networks this room may live on. Every change needs the
//! room password, typed by the Human at a terminal.

use murmur_core::{Label, Named, check_name};
use murmur_proto::{NetChange, Nets, Reply, Request, Secret};

use super::{NO_ROOM, Outcome, finish, there};
use crate::{
    CliError, Env,
    args::Net,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    table::{cell, column, table},
    text::clean,
};

/// Switching ends more than murmur's own connections.
const CUTS: &str = "Everything that uses the current network is cut off here: SSH, remote \
                    desktop and murmur's page on your phone.";

pub async fn run(env: &mut Env, command: Option<Net>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    if daemon.status().await?.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let Reply::Nets(nets) = daemon.request(env, &Request::Nets).await? else {
        return Err(CliError::UnexpectedReply);
    };
    let (change, done) = match command.unwrap_or(Net::List) {
        Net::List => {
            if env.json {
                env.print_json(&nets)?;
            } else {
                let text = view(&env.look(), &nets);
                env.print(&text)?;
            }
            return Ok(exit::OK);
        }
        Net::Add { name } => {
            let name = check_name(Named::Net, &name)?;
            if let Some(active) = &nets.active {
                env.note(&format!(
                    "This machine is on {}, run by {}.",
                    clean(&active.tailnet),
                    clean(&active.server)
                ));
            }
            let done = format!("{name} is a trusted net now, and this machine may work on it.");
            (NetChange::Add { name }, done)
        }
        Net::Rename { net, name } => {
            let net: Label = net.parse()?;
            let name = check_name(Named::Net, &name)?;
            let done = format!("{net} is now called {name}.");
            (NetChange::Rename { net, name }, done)
        }
        Net::Remove { net } => {
            let net: Label = net.parse()?;
            let done = format!("{net} is no longer trusted.");
            (NetChange::Remove { net }, done)
        }
        Net::Allow { net, machine } => allow(&net, &machine, true)?,
        Net::Deny { net, machine } => allow(&net, &machine, false)?,
        Net::Move { net, yes } => {
            let net: Label = net.parse()?;
            if !yes.yes {
                env.note(
                    "Every machine then has to switch to that net itself. Machines on other nets \
                     cannot reach each other.",
                );
            }
            env.confirm(&format!("Move the whole room to {net}?"), yes.yes)?;
            let done = format!(
                "The room belongs to {net} now. Run `murmur net use {net}` on each machine."
            );
            (NetChange::Move { net }, done)
        }
        Net::Use { net, yes } => {
            let net: Label = net.parse()?;
            if env.on.is_some() {
                // That machine says what happens, and the PIN is enough.
                env.sure = yes.yes;
                let password = Secret::default();
                let change = NetChange::Use { net };
                let request = Request::ChangeNets { change, password };
                let reply = daemon.perform(env, &request).await?;
                return finish(env, &reply, "Done.");
            }
            if !yes.yes {
                env.note(CUTS);
            }
            env.confirm(&format!("Switch this machine to {net}?"), yes.yes)?;
            let done = format!("This machine is on {net} now.");
            (NetChange::Use { net }, done)
        }
    };
    if env.on.is_some() {
        return Err(there::not_there());
    }
    let password = env.pin("Room password: ")?;
    let password = password.ok_or(CliError::PasswordNeedsTerminal)?;
    if password.0.is_empty() {
        return Err(CliError::PasswordMissing);
    }
    let request = Request::ChangeNets { change, password };
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
}

fn allow(net: &str, machine: &str, allowed: bool) -> Result<(NetChange, String), CliError> {
    let (net, machine): (Label, Label) = (net.parse()?, machine.parse()?);
    let done = if allowed {
        format!("{machine} may work on {net} now.")
    } else {
        format!("{machine} may no longer work on {net}.")
    };
    let change = NetChange::Allow {
        net,
        machine,
        allowed,
    };
    Ok((change, done))
}

fn view(look: &Look, nets: &Nets) -> String {
    let mut text = String::new();
    if nets.trusted.is_empty() {
        text += "No net is trusted yet, so this room works on any network.\n";
    } else {
        let rows = nets.trusted.iter().map(|net| {
            let mut state = Vec::new();
            if nets.room.as_ref() == Some(&net.name) {
                state.push("room");
            }
            if nets.active.as_ref() == Some(&net.id) {
                state.push("active here");
            }
            let machines: Vec<_> = net.machines.iter().map(Label::as_str).collect();
            vec![
                cell(Tone::Strong, net.name.as_str()),
                cell(Tone::Good, state.join(", ")),
                machines.join(", ").into(),
                cell(Tone::Quiet, clean(&net.id.server)),
            ]
        });
        let columns = [
            column("NET"),
            column("STATE"),
            column("MACHINES").flexible(),
            column("SERVER").optional(1),
        ];
        text += &table(look, &columns, &rows.collect::<Vec<_>>());
    }
    let others = nets.found.iter().filter(|net| net.trusted.is_none());
    let others: Vec<_> = others
        .map(|net| match net.nickname.as_str() {
            "" => clean(&net.tailnet),
            nickname => format!("{} ({})", clean(nickname), clean(&net.tailnet)),
        })
        .collect();
    if !others.is_empty() {
        text += &format!(
            "\nAlso logged in here, but not trusted: {}\n",
            others.join(", ")
        );
    }
    let is_new = nets.active.as_ref().is_some_and(|active| {
        let mut trusted = nets.trusted.iter();
        !trusted.any(|net| net.id == *active)
    });
    text += "\n";
    text += &look.hint(if is_new {
        "Trust the network this machine is on with `murmur net add <name>`."
    } else {
        "Switch this machine with `murmur net use <net>`, and move the room with \
         `murmur net move <net>`."
    });
    text
}
