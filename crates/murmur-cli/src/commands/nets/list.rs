//! The one list of nets: each machine on each net, and the nets that are new.

use murmur_client::ClientError;
use murmur_proto::{
    LoginAsk, LoginReply, NEVER_ACTIVE, NetCondition, NetId, NetLine, NetList, NetMachine,
    NetsRoom, NewNet,
};

use crate::{
    CliError, Env,
    commands::Outcome,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    table::{Cell, cell, column, table},
    text::clean,
};

/// `None` if there is no password for all rooms yet, or if the daemon is older.
pub async fn ask(daemon: &mut Daemon) -> Result<Option<NetList>, CliError> {
    match daemon.ask_login(LoginAsk::Nets).await {
        Ok(LoginReply::Nets(list)) => Ok(Some(list)),
        Ok(_) => Ok(None),
        Err(CliError::Client(ClientError::Refused(failure))) if failure.code == "password.none" => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

pub fn needs_password() -> CliError {
    CliError::Usage {
        message: "this needs one password for all your rooms".into(),
        fix: "set it with `murmur password`, then try again".into(),
    }
}

fn named<'a>(list: &'a NetList, network: &str) -> Result<Vec<&'a NewNet>, CliError> {
    let found: Vec<_> = list
        .new
        .iter()
        .filter(|one| one.net.tailnet == network)
        .collect();
    match found.is_empty() {
        true => Err(CliError::Usage {
            message: format!("murmur found no new net {network:?}"),
            fix: "run `murmur net` to see the new nets".into(),
        }),
        false => Ok(found),
    }
}

/// The new net that was typed, if murmur knows all of it.
pub fn found(list: &NetList, network: &str) -> Result<NetId, CliError> {
    let found = named(list, network)?;
    let mut known = found.iter().filter_map(|one| one.net.id());
    match (known.next(), known.next()) {
        (Some(net), None) => Ok(net),
        (Some(_), Some(_)) => Err(CliError::Usage {
            message: format!("two servers have a net {network:?}"),
            fix: "add the right one in the window or on the page".into(),
        }),
        (None, _) => Err(CliError::Usage {
            message: format!("{network:?} cannot be added yet"),
            fix: NEVER_ACTIVE.into(),
        }),
    }
}

pub async fn ignore(env: &mut Env, daemon: &mut Daemon, list: &NetList, network: &str) -> Outcome {
    for one in named(list, network)? {
        let net = one.net.clone();
        daemon.ask_login(LoginAsk::IgnoreNet { net }).await?;
    }
    if env.json {
        env.print_json(&serde_json::json!({ "ignored": network }))?;
    } else {
        env.print(&format!(
            "murmur does not offer {} again. `murmur net add <name> --found {}` still adds it.\n",
            clean(network),
            clean(network)
        ))?;
    }
    Ok(exit::OK)
}

pub fn view(look: &Look, list: &NetList) -> String {
    let mut text = String::new();
    if list.nets.is_empty() {
        text += "You have no net yet, so your rooms work on any network.\n";
    }
    for net in &list.nets {
        text += &one(look, net);
        text.push('\n');
    }
    if !list.without.is_empty() {
        let rooms = rooms(&list.without);
        text += &format!("Rooms on none of these nets: {rooms}\n");
    }
    for room in &list.guest {
        let net = room.net.as_ref().map_or("no net", |net| net.as_str());
        text += &format!("You are a guest in {}, on {}.\n", room.room, clean(net));
    }
    for new in &list.new {
        text += &offer(look, new);
    }
    if let Some(moving) = &list.moving {
        text += &super::moves::view(look, moving);
    }
    text += &look.hint(
        "Move a room with `murmur net move <net>`. It shows first what happens. \
         Switch only this machine with `murmur net use <net>`.",
    );
    text
}

fn rooms(rooms: &[NetsRoom]) -> String {
    let names: Vec<_> = rooms
        .iter()
        .map(|room| match room.is_here {
            true => room.name.to_string(),
            false => format!("{} (not on this machine)", room.name),
        })
        .collect();
    names.join(", ")
}

fn one(look: &Look, net: &NetLine) -> String {
    let mut text = look.heading(net.name.as_str());
    text += &format!(
        "\n{}\n",
        look.paint(
            Tone::Quiet,
            &format!("{} on {}", clean(&net.id.tailnet), clean(&net.id.server))
        )
    );
    text += &match net.rooms.is_empty() {
        true => "No room is on it.\n".to_owned(),
        false => format!("Rooms: {}\n", rooms(&net.rooms)),
    };
    let rows: Vec<_> = net.machines.iter().map(|one| row(look, one)).collect();
    let columns = [column("MACHINE"), column("ON THIS NET").flexible()];
    text += &table(look, &columns, &rows);
    // Each advice once.
    let mut advice: Vec<_> = net
        .machines
        .iter()
        .filter(|one| one.online)
        .filter_map(|one| Some(format!("{}: {}", one.name, one.state.about()?)))
        .collect();
    advice.dedup();
    for line in advice {
        text += &look.hint(&line);
    }
    text
}

fn row(look: &Look, one: &NetMachine) -> Vec<Cell> {
    let name = match one.is_this {
        true => format!("{} (this machine)", one.name),
        false => one.name.to_string(),
    };
    let mut state = match one.online {
        true => one.state.words().to_owned(),
        false => match one.seen {
            Some(at) => format!("off, seen {}", look.time(at)),
            None => "off or unknown".into(),
        },
    };
    if !one.online && matches!(one.state, NetCondition::SignedIn | NetCondition::Active) {
        state += ". It was signed in";
    }
    if one.is_off {
        state += ". You took it off this net";
    }
    let tone = match (one.online, one.state) {
        (true, NetCondition::Active) => Tone::Good,
        (true, NetCondition::SignedIn) => Tone::Plain,
        _ => Tone::Quiet,
    };
    vec![cell(Tone::Strong, name), cell(tone, state)]
}

fn offer(look: &Look, new: &NewNet) -> String {
    let machines: Vec<_> = new.machines.iter().map(|name| name.as_str()).collect();
    let (name, machines) = (clean(&new.net.tailnet), machines.join(", "));
    if new.is_ignored {
        return format!("You ignore the net {name}, found on {machines}.\n");
    }
    let mut text = format!("New net found on {machines}: {name}\n");
    text += &look.hint(&match new.net.server {
        Some(_) => format!(
            "Add it with `murmur net add <name> --found {name}`, or ignore it with \
             `murmur net ignore {name}`."
        ),
        None => format!("{NEVER_ACTIVE} To ignore it, run `murmur net ignore {name}`."),
    });
    text
}
