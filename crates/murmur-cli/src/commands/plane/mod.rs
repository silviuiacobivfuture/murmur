//! `murmur plane`: the connection to where the tasks are kept.

mod address;
mod connect;

use murmur_proto::{PlaneAsk, PlaneInfo, PlaneProject, Refused, Reply, Request, Status};

use super::{
    NO_ROOM, Outcome,
    changes::{by_hand, refused},
    finish,
};
use crate::{
    CliError, Env,
    args::Plane,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, count, indent},
};

const OFF: &str = "This room is not connected to Plane, so tasks are off. Plane is a program for \
                   projects that you or your company runs, or its paid cloud. `murmur plane \
                   connect` leads you through it.";

pub async fn run(env: &mut Env, command: Option<Plane>) -> Outcome {
    match command.unwrap_or(Plane::Status) {
        Plane::Status => status(env).await,
        Plane::Connect { address, key_file } => {
            connect::run(env, address, key_file.as_deref()).await
        }
        Plane::Look => look(env).await,
        Plane::Disconnect => disconnect(env).await,
    }
}

async fn status(env: &mut Env) -> Outcome {
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        let teams = status.teams.iter().filter_map(|team| {
            let settings = team.settings.as_ref()?;
            let is_used = settings.tasks || !settings.projects.is_empty();
            is_used.then(|| {
                serde_json::json!({ "team": team.name, "tasks": settings.tasks,
                    "projects": settings.projects })
            })
        });
        let teams: Vec<_> = teams.collect();
        env.print_json(&serde_json::json!({ "plane": status.plane, "teams": teams }))?;
        return Ok(exit::OK);
    }
    let text = match &status.plane {
        _ if status.room.is_none() => NO_ROOM.into(),
        None => OFF.into(),
        Some(plane) => view(&env.look(), &status, plane),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn view(look: &Look, status: &Status, plane: &PlaneInfo) -> String {
    let place = format!("{}/{}", clean(&plane.address), clean(&plane.workspace));
    let mut text = look.heading("Plane");
    let you = match &plane.you {
        Some(you) => clean(&you.name),
        None => "not chosen, so every task from Plane waits for your yes".into(),
    };
    let last = match plane.at {
        Some(at) => look.time(at),
        None => "not read yet".into(),
    };
    let keepers: Vec<_> = plane.keepers.iter().map(|name| clean(name)).collect();
    let mut rows = vec![
        ("Address", place),
        ("Account", clean(&plane.account.name)),
        ("You", you),
        ("The key is on", keepers.join(", ")),
        ("Last answer", last),
    ];
    if plane.unsent > 0 {
        let unsent = count(plane.unsent, "change", "changes");
        rows.push(("Not sent yet", format!("{unsent}, until Plane answers")));
    }
    for (name, value) in rows {
        text += &indent(&format!("{name}: {value}"), 2, look.width);
    }
    if let Some(problem) = &plane.problem {
        let words = format!(
            "! {}: {}. Fix: {}.",
            clean(&problem.message),
            clean(&problem.why),
            clean(&problem.fix)
        );
        text += &look.paint(Tone::Bad, indent(&words, 2, look.width).trim_end());
        text.push('\n');
    }
    let used: Vec<_> = status
        .teams
        .iter()
        .filter_map(|team| {
            let settings = team.settings.as_ref()?;
            let is_used = settings.tasks || !settings.projects.is_empty();
            is_used.then(|| format!("@{}: tasks {}", team.name, super::teams::tasks(settings)))
        })
        .collect();
    text += &format!("\n{}", look.heading("Teams"));
    for line in &used {
        text += &indent(line, 2, look.width);
    }
    if used.is_empty() {
        text += &indent(
            "None works with tasks yet. `murmur teams project <team> add <key>` gives one its \
             project, and `murmur teams tasks <team> on` turns them on.",
            2,
            look.width,
        );
    }
    text + "\n"
        + &look.hint(
            "`murmur plane look` shows what the key opens now, and `murmur tasks refresh` looks \
             for new tasks.",
        )
}

async fn look(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.plane.is_none() {
        return Err(refused(&Refused::PlaneNotConnected));
    }
    let ask = Request::Plane(PlaneAsk::Projects);
    let Reply::PlaneProjects { projects: found } = daemon.request(env, &ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&serde_json::json!({ "projects": found }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let size = count(found.len(), "project", "projects");
    let mut text = format!("The key opens {size}.\n");
    text += &projects(&look, &found, &users(&status));
    let has_more = found.iter().any(|project| !project.connected);
    text += &look.hint(match has_more {
        true => {
            "It also opens projects that no team uses. Give one to a team with `murmur teams \
             project <team> add <key>`, or take murmur's account out of it in Plane."
        }
        false => "It opens only what your teams use.",
    });
    env.print(&text)?;
    Ok(exit::OK)
}

/// Which team works in which project, by its key.
fn users(status: &Status) -> Vec<(String, String)> {
    let teams = status.teams.iter();
    let teams = teams.filter_map(|team| Some((&team.name, team.settings.as_ref()?)));
    teams
        .flat_map(|(name, settings)| {
            let projects = settings.projects.iter();
            projects.map(move |one| (one.key.clone(), format!("@{name}")))
        })
        .collect()
}

/// What a key opens, a line for each project.
fn projects(look: &Look, projects: &[PlaneProject], users: &[(String, String)]) -> String {
    let line = |project: &PlaneProject| {
        let mut line = format!("- {}  {}", clean(&project.key), clean(&project.name));
        if !project.writes {
            line += ", only to read, agents cannot work there";
        }
        let teams = users.iter().filter(|(key, _)| *key == project.key);
        let teams: Vec<_> = teams.map(|(_, team)| team.as_str()).collect();
        if !teams.is_empty() {
            line += &format!(", used by {}", teams.join(" and "));
        }
        indent(&line, 2, look.width)
    };
    projects.iter().map(line).collect()
}

async fn disconnect(env: &mut Env) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let Some(plane) = &status.plane else {
        return Err(refused(&Refused::PlaneNotConnected));
    };
    let keepers: Vec<_> = plane.keepers.iter().map(|name| clean(name)).collect();
    let keepers = match keepers.is_empty() {
        true => "every machine that has it".into(),
        false => keepers.join(", "),
    };
    env.note(&format!(
        "murmur deletes the key on {keepers}. Your agents get no more tasks, and the list of \
         tasks is empty."
    ));
    if plane.unsent > 0 {
        let unsent = count(plane.unsent, "change is", "changes are");
        env.note(&format!("! {unsent} not in Plane yet, and would be lost."));
    }
    env.note("Still as before: all tasks stay in Plane, as they are. Teams keep their projects.");
    env.confirm_with("Disconnect Plane?", false)?;
    let keys = address::page(&plane.address, connect::KEY_PAGE);
    let done = format!(
        "Plane is disconnected. Delete the key in Plane too: {}",
        clean(&keys)
    );
    let ask = Request::Plane(PlaneAsk::Disconnect);
    let reply = daemon.perform(env, &ask).await?;
    finish(env, &reply, &done)
}
