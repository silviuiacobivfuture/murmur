//! `murmur room`: all about a room, and what changes it.

mod level;
mod show;
mod work;

use murmur_core::{Label, Named, check_name};
use murmur_proto::{ArrangeAsk, Change, Reply, Request, RoomInfo, Status};

pub use show::{agents_in, tasks};
pub use work::{project_ref, role, unlock};

use super::{
    NO_ROOM, Outcome, changes, create, defaults, finish, members, perform, settings, templates,
    there, welcome,
};
use crate::{
    Env,
    args::{self, Asker},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    table::{Cell, cell, column, table},
};

pub async fn run(env: &mut Env, command: Option<args::Room>) -> Outcome {
    use args::Room;
    match command.unwrap_or(Room::Show) {
        Room::Show => show(env).await,
        Room::List { on } => {
            there::set(env, on.on).await?;
            list(env).await
        }
        Room::New {
            name,
            mut entry,
            protection,
            on,
        } => {
            there::set(env, on.on).await?;
            let name = check_name(Named::Room, &name)?;
            let mut daemon = Daemon::connect(env).await?;
            if let Some(machine) = env.on.clone() {
                entry.machine = entry.machine.or(Some(machine.to_string()));
                let how = (&entry, &protection);
                create::room(env, &mut daemon, &name, how, true, false).await?;
                let done = format!(
                    "The room {name} is there, on {machine}. To bring another machine into it, \
                     run `murmur join {name}` on that machine."
                );
                return finish(env, &Reply::Done, &done);
            }
            create::room(env, &mut daemon, &name, (&entry, &protection), true, true).await?;
            members::after_creating(env, &mut daemon).await?;
            let status = daemon.status().await?;
            welcome::show(env, status)
        }
        Room::Agents { on } => {
            there::set(env, on.on).await?;
            members::run(env).await
        }
        Room::Set {
            what,
            text,
            file,
            back,
            writer,
        } => {
            let source = work::Source {
                file: file.as_deref(),
                back,
            };
            work::text(env, what, text, source, &writer).await
        }
        Room::Role {
            agent,
            roles,
            writer,
        } => work::role(env, &agent, &roles, &writer).await,
        Room::Project {
            agent,
            project,
            review,
            asker,
        } => work::project(env, &agent, project, review.as_deref(), &asker).await,
        Room::Tasks { switch, asker } => work::tasks(env, switch, &asker).await,
        Room::Finisher { who, asker } => work::finisher(env, who, &asker).await,
        Room::Level { project, level } => level::level(env, project, level).await,
        Room::Check {
            project,
            check,
            switch,
        } => level::check(env, &project, check, switch).await,
        Room::Program {
            project,
            command,
            none,
        } => level::program(env, &project, command, none).await,
        Room::Others { what, asker } => work::others(env, what, &asker).await,
        Room::Template { command } => templates::run(env, command).await,
        Room::Rename {
            room,
            name,
            asker,
            on,
        } => {
            there::set(env, on.on).await?;
            rename(env, room, &name, &asker).await
        }
        Room::Password { password_stdin } => password(env, password_stdin).await,
    }
}

/// Everything about the room that is shown.
async fn show(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let set = defaults::get(env, &mut daemon).await?;
    if env.json {
        env.print_json(&serde_json::json!({
            "room": status.room,
            "lead": status.lead,
            "settings": status.settings,
            "machines": status.machines,
            "humans": status.humans,
            "pin_set": status.pin_set,
            "defaults": { "password": set.password, "pin": set.pin },
        }))?;
        return Ok(exit::OK);
    }
    let text = match status.room.is_none() {
        true => NO_ROOM.into(),
        false => show::full(&env.look(), &status, set),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

async fn list(env: &mut Env) -> Outcome {
    if env.on.is_some() {
        let rooms = settings::get(env).await?.rooms;
        if env.json {
            env.print_json(&serde_json::json!({ "rooms": rooms }))?;
        } else {
            let text = settings::rooms(&env.look(), &rooms);
            env.print(&text)?;
        }
        return Ok(exit::OK);
    }
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        env.print_json(&serde_json::json!({ "rooms": status.rooms }))?;
        return Ok(exit::OK);
    }
    let text = match status.rooms.is_empty() {
        true => NO_ROOM.into(),
        false => view(&env.look(), &status),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

async fn rename(env: &mut Env, room: String, name: &str, asker: &Asker) -> Outcome {
    let name = check_name(Named::Room, name)?;
    env.room = Some(room);
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let done = format!(
        "The room is called {name} now. Everything in it stays. Machines that join from now on \
         use the new name."
    );
    // Everybody but the Human at a terminal can only ask for it.
    if env.on.is_none() && (asker.by.is_some() || !changes::is_by_hand(env)) {
        let change = Change::RenameRoom { name };
        return changes::propose(env, &mut daemon, &status, change, asker, &done).await;
    }
    let request = Request::Arrange(ArrangeAsk::RenameRoom { name });
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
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
            match room.is_ready {
                Some(true) => cell(Tone::Good, "yes"),
                Some(false) => cell(Tone::Warn, "no"),
                None => "".into(),
            },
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
        column("READY").optional(1),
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
    let mut current = None;
    if !from_stdin && status.room.is_some() {
        env.note(match status.pin_set {
            true => {
                "Enter the current password first. Then your other machines take the new one too. \
                 If you forgot it, press Enter. Machines can then join with the new one, but the \
                 old one still counts to reset the PIN or to allow something from afar."
            }
            false => {
                "Enter the current password first. If you forgot it, press Enter: machines can \
                 then join with the new one, but this machine cannot set or reset a PIN with it."
            }
        });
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
