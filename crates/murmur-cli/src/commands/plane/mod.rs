//! `murmur plane`: the connection to where the tasks are kept.

mod accounts;
mod address;
mod connect;
mod key;

use murmur_proto::{PlaneAsk, PlaneInfo, PlaneProject, Refused, Reply, Request, Status};

use super::{
    NO_ROOM, Outcome,
    changes::refused,
    rooms::{agents_in, tasks},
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
        Plane::Accounts => accounts::list(env).await,
        Plane::Connect {
            address,
            name,
            switch,
            key_file,
            on,
        } => {
            crate::commands::there::set(env, on.on).await?;
            let wanted = connect::Wanted {
                address,
                name,
                switch,
            };
            connect::run(env, wanted, key_file.as_deref()).await
        }
        Plane::Key { account, key_file } => {
            accounts::new_key(env, account.as_ref(), key_file.as_deref()).await
        }
        Plane::Rename { account, name } => accounts::rename(env, &account, name).await,
        Plane::Use { account, .. } => accounts::use_here(env, account.as_ref()).await,
        Plane::Projects {
            projects,
            none,
            asker,
        } => accounts::projects(env, &projects, none, &asker).await,
        Plane::Look => look(env).await,
        Plane::Disconnect { account } => accounts::disconnect(env, account.as_ref()).await,
    }
}

async fn status(env: &mut Env) -> Outcome {
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        env.print_json(&serde_json::json!({ "plane": status.plane,
            "tasks": status.settings.tasks, "projects": status.settings.projects }))?;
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
    let name = plane.connection.as_ref().map(|(_, name)| name.to_string());
    let mut rows = vec![
        (
            "Called",
            name.unwrap_or_else(|| "its key is not here yet".into()),
        ),
        ("Address", place),
        ("Account", clean(&plane.account.name)),
        ("You", you),
        ("The key is on", keepers.join(", ")),
        ("Last answer", last),
    ];
    if let Some(reader) = &plane.asker {
        rows.push(("Reads tasks for all", clean(reader)));
    }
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
    text += &format!("\n{}", look.heading("In this room"));
    let mut lines = vec![format!("Tasks: {}", tasks(&status.settings))];
    if !status.settings.tasks {
        lines.push("`murmur room tasks on` turns them on.".into());
    }
    let projects = status.settings.projects.iter();
    for one in projects {
        lines.push(match workers(status, &one.key).join(", ") {
            none if none.is_empty() => format!("{}: no agent yet", clean(&one.key)),
            agents => format!("{}: {agents}", clean(&one.key)),
        });
        let lacks = one.plane_lacks().into_iter();
        lines.extend(lacks.map(|lack| format!("  {lack}")));
    }
    if status.settings.projects.is_empty() {
        lines.push(
            "The room has no project yet. `murmur plane projects` chooses them, and `murmur room \
             project <agent@machine>` gives one to an agent."
                .into(),
        );
    }
    for line in lines {
        text += &indent(&line, 2, look.width);
    }
    text + "\n"
        + &look.hint(
            "`murmur plane look` shows what the key opens now, and `murmur tasks refresh` looks \
             for new tasks. `murmur plane accounts` shows all your accounts.",
        )
}

/// The projects that the key opens. Connecting right before can have used up what Plane
/// allows in a minute, so this waits as `connect` does.
pub async fn reachable(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<PlaneProject>, CliError> {
    let ask = Request::Plane(PlaneAsk::Projects { account: None });
    loop {
        match daemon.request(env, &ask).await {
            Ok(Reply::PlaneProjects { projects }) => return Ok(projects),
            Ok(_) => return Err(CliError::UnexpectedReply),
            Err(error) if connect::wait(env, &error).await => {}
            Err(error) => return Err(error),
        }
    }
}

async fn look(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.plane.is_none() {
        return Err(refused(&Refused::PlaneNotConnected));
    }
    let found = reachable(env, &mut daemon).await?;
    if env.json {
        env.print_json(&serde_json::json!({ "projects": found }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let size = count(found.len(), "project", "projects");
    let mut text = format!("The key opens {size}.\n");
    text += &projects(&look, &found, &status);
    let has_more = found.iter().any(|project| !project.connected);
    text += &look.hint(match has_more {
        true => {
            "It also opens projects that no agent uses. Give one to an agent with `murmur room \
             project <agent@machine>`, or take the account of the key out of it in Plane."
        }
        false => "It opens only what your agents use.",
    });
    env.print(&text)?;
    Ok(exit::OK)
}

/// Who works in a project, by its key.
fn workers(status: &Status, key: &str) -> Vec<String> {
    let agents = agents_in(status, key);
    agents.map(|one| one.agent.to_string()).collect()
}

/// What a key opens, a line for each project.
fn projects(look: &Look, projects: &[PlaneProject], status: &Status) -> String {
    let line = |project: &PlaneProject| {
        let mut line = format!("- {}  {}", clean(&project.key), clean(&project.name));
        if !project.writes {
            line += ", only to read, agents cannot work there";
        }
        let agents = workers(status, &project.key);
        if !agents.is_empty() {
            line += &format!(", used by {}", agents.join(", "));
        }
        indent(&line, 2, look.width)
    };
    projects.iter().map(line).collect()
}
