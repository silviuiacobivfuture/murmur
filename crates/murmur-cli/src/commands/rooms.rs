//! `murmur session`.

use murmur_core::Label;
use murmur_proto::{Request, SessionInfo, Status};

use super::{NO_SESSION, Outcome, perform, roles, setup, welcome};
use crate::{
    Env, args,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    table::{Cell, cell, column, table},
};

pub async fn run(env: &mut Env, command: Option<args::Session>) -> Outcome {
    match command.unwrap_or(args::Session::List) {
        args::Session::List => {
            let status = Daemon::connect(env).await?.status().await?;
            if env.json {
                env.print_json(&serde_json::json!({ "sessions": status.sessions }))?;
                return Ok(exit::OK);
            }
            let text = match status.sessions.is_empty() {
                true => NO_SESSION.into(),
                false => view(&env.look(), &status),
            };
            env.print(&text)?;
            Ok(exit::OK)
        }
        args::Session::New { name, entry } => {
            let mut daemon = Daemon::connect(env).await?;
            setup::create(env, &mut daemon, &name.parse()?, &entry, true).await?;
            let status = daemon.status().await?;
            welcome::show(env, status)
        }
        args::Session::Home { machine } => roles::home(env, machine).await,
        args::Session::Password { password_stdin } => password(env, password_stdin).await,
    }
}

/// Whose a session is, as a word in a list.
fn owner(session: &SessionInfo) -> Cell {
    match (session.is_own, &session.owner) {
        (true, _) => cell(Tone::Good, "you"),
        (false, Some(owner)) => cell(Tone::Warn, format!("{owner}, not you")),
        (false, None) => cell(Tone::Warn, "somebody else"),
    }
}

pub fn view(look: &Look, status: &Status) -> String {
    let row = |session: &SessionInfo| {
        let agents: Vec<_> = session.agents.iter().map(Label::as_str).collect();
        let waiting = session.waiting;
        vec![
            cell(Tone::Strong, session.name.as_str()),
            owner(session),
            format!("{} of {} online", session.online, session.machines).into(),
            agents.join(", ").into(),
            match waiting {
                0 => "".into(),
                _ => cell(Tone::Warn, format!("{waiting} for you")),
            },
            cell(Tone::Quiet, session.id.chars().take(8).collect::<String>()),
        ]
    };
    let rows: Vec<_> = status.sessions.iter().map(row).collect();
    let columns = [
        column("SESSION"),
        column("OWNER"),
        column("MACHINES").optional(3),
        column("AGENTS HERE").optional(2),
        column("WAITING"),
        column("ID").optional(4),
    ];
    let mut text = table(look, &columns, &rows);
    if status.sessions.len() > 1 {
        text += &look.hint("Add `--session <name>` to any command to choose one.");
    }
    text
}

async fn password(env: &mut Env, from_stdin: bool) -> Outcome {
    // Fail before asking for a password that could not be used.
    let status = Daemon::connect(env).await?.status().await?;
    // The PIN shows it as well, and is asked for later.
    let mut current = None;
    if !from_stdin && status.session.is_some() && !status.pin_set {
        env.note(
            "Enter the current password first. If you forgot it, press Enter: machines can then \
             join with the new one, but this machine cannot set or reset a PIN with it.",
        );
        current = env
            .pin("Current session password: ")?
            .filter(|password| !password.0.is_empty());
    }
    if !from_stdin {
        env.note("The new password needs at least 10 characters.");
    }
    let password = env.new_password(from_stdin)?;
    perform(
        env,
        &Request::ChangePassword { password, current },
        "The password is changed. Machines already in the session stay in it.",
    )
    .await
}
