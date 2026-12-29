//! `murmur room`.

use murmur_core::{Label, Named, check_name};
use murmur_proto::{Request, RoomInfo, Status};

use super::{NO_ROOM, Outcome, leading, perform, setup, welcome};
use crate::{
    Env, args,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    table::{Cell, cell, column, table},
};

pub async fn run(env: &mut Env, command: Option<args::Room>) -> Outcome {
    match command.unwrap_or(args::Room::List) {
        args::Room::List => {
            let status = Daemon::connect(env).await?.status().await?;
            if env.json {
                env.print_json(&serde_json::json!({ "sessions": status.rooms }))?;
                return Ok(exit::OK);
            }
            let text = match status.rooms.is_empty() {
                true => NO_ROOM.into(),
                false => view(&env.look(), &status),
            };
            env.print(&text)?;
            Ok(exit::OK)
        }
        args::Room::New { name, entry } => {
            let mut daemon = Daemon::connect(env).await?;
            setup::create(
                env,
                &mut daemon,
                &check_name(Named::Room, &name)?,
                &entry,
                true,
            )
            .await?;
            let status = daemon.status().await?;
            welcome::show(env, status)
        }
        args::Room::Home { machine } => leading::place(env, machine).await,
        args::Room::Password { password_stdin } => password(env, password_stdin).await,
    }
}

/// Whose a room is, as a word in a list.
fn owner(room: &RoomInfo) -> Cell {
    match (room.is_own, &room.owner) {
        (true, _) => cell(Tone::Good, "you"),
        (false, Some(owner)) => cell(Tone::Warn, format!("{owner}, not you")),
        (false, None) => cell(Tone::Warn, "somebody else"),
    }
}

pub fn view(look: &Look, status: &Status) -> String {
    let row = |room: &RoomInfo| {
        let agents: Vec<_> = room.agents.iter().map(Label::as_str).collect();
        let waiting = room.waiting;
        vec![
            cell(Tone::Strong, room.name.as_str()),
            owner(room),
            format!("{} of {} online", room.online, room.machines).into(),
            agents.join(", ").into(),
            match waiting {
                0 => "".into(),
                _ => cell(Tone::Warn, format!("{waiting} for you")),
            },
            cell(Tone::Quiet, room.id.chars().take(8).collect::<String>()),
        ]
    };
    let rows: Vec<_> = status.rooms.iter().map(row).collect();
    let columns = [
        column("ROOM"),
        column("OWNER"),
        column("MACHINES").optional(3),
        column("AGENTS HERE").optional(2),
        column("WAITING"),
        column("ID").optional(4),
    ];
    let mut text = table(look, &columns, &rows);
    if status.rooms.len() > 1 {
        text += &look.hint("Add `--room <name>` to any command to choose one.");
    }
    text
}

async fn password(env: &mut Env, from_stdin: bool) -> Outcome {
    // Fail before asking for a password that could not be used.
    let status = Daemon::connect(env).await?.status().await?;
    // The PIN shows it as well, and is asked for later.
    let mut current = None;
    if !from_stdin && status.room.is_some() && !status.pin_set {
        env.note(
            "Enter the current password first. If you forgot it, press Enter: machines can then \
             join with the new one, but this machine cannot set or reset a PIN with it.",
        );
        current = env
            .pin("Current room password: ")?
            .filter(|password| !password.0.is_empty());
    }
    if !from_stdin {
        env.note("The new password needs at least 10 characters.");
    }
    let password = env.new_password(from_stdin)?;
    perform(
        env,
        &Request::ChangePassword { password, current },
        "The password is changed. Machines already in the room stay in it.",
    )
    .await
}
