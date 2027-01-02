//! The accounts that are connected: which ones, their keys and names, and what the room
//! uses of them.

use std::path::Path;

use murmur_core::Label;
use murmur_proto::{
    AccountInfo, Change, PlaneAsk, ProjectRef, Refused, Reply, Request, Secret, Status,
};

use super::{
    address::page,
    connect,
    key::{KEPT, KEY_PAGE, key_in, typed_key},
    workers,
};
use crate::{
    CliError, Env,
    args::Asker,
    commands::{
        NO_ROOM, Outcome,
        changes::{self, by_hand, refused},
        finish,
        rooms::project_ref,
    },
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, count, indent},
};

const NONE: &str = "No account in Plane is connected. `murmur plane connect` leads you through it.";

async fn all(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<AccountInfo>, CliError> {
    match daemon
        .request(env, &Request::Plane(PlaneAsk::Accounts))
        .await?
    {
        Reply::PlaneAccounts { accounts } => Ok(accounts),
        _ => Err(CliError::UnexpectedReply),
    }
}

/// The one with this name, or that of the room.
async fn find(
    env: &mut Env,
    daemon: &mut Daemon,
    name: Option<&Label>,
) -> Result<AccountInfo, CliError> {
    let mut accounts = all(env, daemon).await?.into_iter();
    let found = match name {
        Some(name) => accounts.find(|one| one.name == *name),
        None => accounts.find(|one| one.here),
    };
    found.ok_or_else(|| {
        refused(&match name {
            Some(name) => Refused::PlaneAccountUnknown(name.to_string()),
            None => Refused::PlaneNotConnected,
        })
    })
}

pub async fn list(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    if daemon.status().await?.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let accounts = all(env, &mut daemon).await?;
    if env.json {
        env.print_json(&serde_json::json!({ "accounts": accounts }))?;
        return Ok(exit::OK);
    }
    if accounts.is_empty() {
        env.print(NONE)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut text = look.heading("Your accounts in Plane");
    for one in &accounts {
        text += &account(&look, one);
    }
    text += &look.hint(
        "`murmur plane use <name>` chooses the one of this room. `murmur plane key <name>` gives \
         one a new key.",
    );
    env.print(&text)?;
    Ok(exit::OK)
}

fn account(look: &Look, one: &AccountInfo) -> String {
    let here = if one.here { ", used in this room" } else { "" };
    let mut text = indent(&format!("{}{here}", one.name), 2, look.width);
    let rooms: Vec<_> = one.rooms.iter().map(Label::as_str).collect();
    let rooms = match rooms.is_empty() {
        true => "none on this machine".into(),
        false => rooms.join(", "),
    };
    let machines: Vec<_> = one.machines.iter().map(|name| clean(name)).collect();
    for (name, value) in [
        (
            "Address",
            format!("{}/{}", clean(&one.address), clean(&one.workspace)),
        ),
        ("Account", clean(&one.account.name)),
        ("Rooms", rooms),
        ("The key is on", machines.join(", ")),
    ] {
        text += &indent(&format!("{name}: {value}"), 4, look.width);
    }
    if let Some(problem) = &one.problem {
        let words = format!(
            "! {}: {}. Fix: {}.",
            clean(&problem.message),
            clean(&problem.why),
            clean(&problem.fix)
        );
        text += &look.paint(Tone::Bad, indent(&words, 4, look.width).trim_end());
        text.push('\n');
    }
    text
}

/// A new key for the same account. It counts on all machines.
pub async fn new_key(env: &mut Env, name: Option<&Label>, file: Option<&Path>) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let one = find(env, &mut daemon, name).await?;
    let from_file = file.map(|path| key_in(env, path)).transpose()?;
    daemon.unlock(env, &status).await?;
    let key = match from_file {
        Some(key) => key,
        None => {
            env.note(&format!(
                "Make a new key in Plane, signed in as {}: open {}, press “Add personal access \
                 token”, and copy it.",
                clean(&one.account.name),
                page(&clean(&one.address), KEY_PAGE)
            ));
            env.note(KEPT);
            typed_key(env)?
        }
    };
    let ask = replace(&one, key);
    let reply = connect::send(env, &mut daemon, &ask).await?;
    let done = format!(
        "{} has the new key, on all your machines. Delete the old one in Plane: {}",
        one.name,
        page(&clean(&one.address), KEY_PAGE)
    );
    finish(env, &reply, &done)
}

fn replace(one: &AccountInfo, key: Secret) -> Request {
    Request::Plane(PlaneAsk::Connect {
        address: one.address.clone(),
        workspace: one.workspace.clone(),
        key,
        you: None,
        // The Human saw that when they connected it, and it is the same one.
        own_account: true,
        name: None,
        account: Some(one.id.clone()),
        switch: false,
    })
}

pub async fn rename(env: &mut Env, name: &Label, new: Label) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let one = find(env, &mut daemon, Some(name)).await?;
    let done = format!("{name} is called {new} now, on all your machines.");
    let ask = Request::Plane(PlaneAsk::Rename {
        account: one.id,
        name: new,
    });
    let reply = daemon.perform(env, &ask).await?;
    finish(env, &reply, &done)
}

pub async fn use_here(env: &mut Env, name: Option<&Label>) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let one = match name {
        Some(name) => Some(find(env, &mut daemon, Some(name)).await?),
        None => None,
    };
    if one.as_ref().is_some_and(|one| one.here) {
        return finish(env, &Reply::Done, "This room uses that account already.");
    }
    let is_same = |plane: &murmur_proto::PlaneInfo| {
        one.as_ref()
            .is_none_or(|one| (&one.address, &one.workspace) == (&plane.address, &plane.workspace))
    };
    if let Some(plane) = &status.plane {
        env.note(match is_same(plane) {
            true => "The agents of this room keep their projects. Tasks stay in Plane.",
            false => {
                "The tasks of this room are then those of the other account. Its agents lose their \
                 projects, and you choose new ones. Tasks stay in Plane."
            }
        });
        lost(env, plane.unsent);
        env.confirm_with("Change the account of this room?", false)?;
    }
    let done = match &one {
        Some(one) => format!(
            "This room uses {} now. `murmur plane projects` chooses its projects.",
            one.name
        ),
        None => "This room uses no account in Plane. The account stays connected.".into(),
    };
    let ask = Request::Plane(PlaneAsk::Use {
        account: one.map(|one| one.id),
    });
    let reply = daemon.perform(env, &ask).await?;
    finish(env, &reply, &done)
}

fn lost(env: &mut Env, unsent: usize) {
    if unsent > 0 {
        let unsent = count(unsent, "change is", "changes are");
        env.note(&format!("! {unsent} not in Plane yet, and would be lost."));
    }
}

pub async fn projects(env: &mut Env, wanted: &[String], none: bool, asker: &Asker) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.plane.is_none() {
        return Err(refused(&Refused::PlaneNotConnected));
    }
    if wanted.is_empty() && !none {
        return show(env, &status);
    }
    let mut projects: Vec<ProjectRef> = Vec::new();
    for typed in wanted {
        let found = project_ref(env, &mut daemon, typed).await?;
        if projects.iter().all(|one| one.id != found.id) {
            projects.push(found);
        }
    }
    let keys: Vec<_> = projects.iter().map(|one| clean(&one.key)).collect();
    let done = match keys.is_empty() {
        true => "The room has only the projects that its agents work in now.".into(),
        false => format!("The projects of this room are chosen: {}.", keys.join(", ")),
    };
    let change = Change::Projects { projects };
    changes::propose(env, &mut daemon, &status, change, asker, &done).await
}

fn show(env: &mut Env, status: &Status) -> Outcome {
    let projects = &status.settings.projects;
    if env.json {
        env.print_json(&serde_json::json!({ "projects": projects }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut text = look.heading("The projects of this room");
    for one in projects {
        let agents = match workers(status, &one.key).join(", ") {
            none if none.is_empty() => "no agent yet".into(),
            agents => agents,
        };
        let line = format!("{}  {}: {agents}", clean(&one.key), clean(&one.name));
        text += &indent(&line, 2, look.width);
    }
    if projects.is_empty() {
        text += &indent("None yet.", 2, look.width);
    }
    text += &look.hint(
        "`murmur plane projects SHOP API` chooses them. `murmur plane look` shows what the key \
         opens.",
    );
    env.print(&text)?;
    Ok(exit::OK)
}

pub async fn disconnect(env: &mut Env, name: Option<&Label>) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let here = status.plane.as_ref();
    // The room is connected, and the key is on a machine that is off. Then only the room
    // gives it up.
    let is_away = name.is_none() && here.is_some_and(|plane| plane.connection.is_none());
    let one = match is_away {
        true => None,
        false => Some(find(env, &mut daemon, name).await?),
    };
    match &one {
        Some(one) => {
            env.note(&format!(
                "murmur deletes the key of {} on all your machines, also on those that are off \
                 now, once they are back.",
                one.name
            ));
            let rooms: Vec<_> = one.rooms.iter().map(Label::as_str).collect();
            if !rooms.is_empty() {
                env.note(&format!(
                    "The agents in {} get no more tasks, and the list of tasks is empty.",
                    rooms.join(", ")
                ));
            }
        }
        None => env.note("This room then uses no account. Its agents get no more tasks."),
    }
    if one.as_ref().is_none_or(|one| one.here) {
        lost(env, here.map_or(0, |plane| plane.unsent));
    }
    env.note("Still as before: all tasks stay in Plane, as they are. Agents keep their projects.");
    env.confirm_with("Disconnect Plane?", false)?;
    let address = one.as_ref().map(|one| &one.address);
    let address = address.or_else(|| here.map(|plane| &plane.address));
    let keys = page(&clean(address.map_or("", String::as_str)), KEY_PAGE);
    let done = format!("Plane is disconnected. Delete the key in Plane too: {keys}");
    let ask = Request::Plane(PlaneAsk::Disconnect {
        account: one.map(|one| one.id),
    });
    let reply = daemon.perform(env, &ask).await?;
    finish(env, &reply, &done)
}
