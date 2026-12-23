//! `murmur setup`: the guided first run. The daemon holds all progress, so
//! stopping at any point and running it again continues from there.

use std::time::Duration;

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::Request;
use tokio::time::{Instant, sleep};

use super::{Outcome, pin, session};
use crate::{
    CliError, Env, args,
    check::{self, Check, Level},
    daemon::Daemon,
    look::Look,
    service::Action,
};

const TRIES: usize = 3;

pub async fn run(env: &mut Env, args: args::Setup) -> Outcome {
    if !is_enrolled(env).await {
        requirements(env).await?;
    }
    let mut daemon = ensure_daemon(env, &args).await?;
    let mut status = daemon.status().await?;
    match &status.session {
        Some(name) => check_same(&args, name)?,
        None => {
            enroll(env, &mut daemon, &args).await?;
            status = daemon.status().await?;
            if !status.pin_set && !args.no_pin && !args.yes.yes && env.can_ask() {
                offer_pin(env, &mut daemon).await?;
            }
        }
    }
    autostart(env, &args)?;
    session::welcome(env, status)
}

/// A machine that is already set up needs no checks to be told so.
async fn is_enrolled(env: &Env) -> bool {
    let Ok(mut daemon) = Daemon::connect(env).await else {
        return false;
    };
    matches!(daemon.status().await, Ok(status) if status.session.is_some())
}

/// Checks the system before anything is changed.
async fn requirements(env: &mut Env) -> Result<(), CliError> {
    env.note("Checking this machine...");
    let checks = check::judge(&check::gather(env).await);
    let attention: Vec<_> = checks
        .iter()
        .filter(|check| check.level != Level::Ok)
        .cloned()
        .collect();
    let good = checks.len() - attention.len();
    let look = Look {
        color: env.err_color,
        ..env.look()
    };
    env.note(
        &(check::view(&look, &attention) + &format!("{good} of {} are fine.\n", checks.len())),
    );
    if !checks.iter().any(Check::blocks) {
        return Ok(());
    }
    if env.json {
        // The error alone would not say what is missing.
        env.print_json(&serde_json::json!({
            "error": CliError::Requirements.failure(), "checks": checks,
        }))?;
        return Err(CliError::Reported(Box::new(CliError::Requirements)));
    }
    Err(CliError::Requirements)
}

/// Rerunning setup is fine, but not to ask for a different session.
fn check_same(args: &args::Setup, current: &Label) -> Result<(), CliError> {
    match args.create.as_ref().or(args.join.as_ref()) {
        Some(asked) if asked != current.as_str() => {
            Err(CliError::AlreadyJoined(current.to_string()))
        }
        _ => Ok(()),
    }
}

async fn enroll(env: &mut Env, daemon: &mut Daemon, args: &args::Setup) -> Result<(), CliError> {
    if let Some(name) = &args.create {
        let name = name.parse()?;
        return create(env, daemon, &name, args).await;
    }
    if args.join.is_some() || args.through.is_some() {
        let (name, through) = (args.join.as_deref(), args.through.as_deref());
        let choice = session::find(env, daemon, name, through).await?;
        return session::enter(env, daemon, &choice, &args.entry).await;
    }
    if !env.can_ask() {
        return Err(CliError::NeedsInput {
            what: "a session to create or join",
            flag: "--create <name> or --join <name>",
        });
    }
    env.note("Looking for sessions on your other machines...");
    let choices = match session::search(env, daemon).await {
        Ok(found) => session::group(found, None),
        Err(CliError::Client(ClientError::Refused(failure))) => {
            env.warn(&failure);
            env.note("You can still create a session now and connect other machines later.");
            Vec::new()
        }
        Err(error) => return Err(error),
    };
    if choices.is_empty() {
        env.note("No existing session was found, so this machine will create one.");
        env.note("If you expected one, press Ctrl+C and run `murmur doctor` on both machines.\n");
    } else {
        env.note("\nFound:");
        for (index, choice) in choices.iter().enumerate() {
            env.note(&format!(
                "  {}  Join {}",
                index + 1,
                session::describe(choice)
            ));
        }
        env.note(&format!("  {}  Create a new session", choices.len() + 1));
        let count = choices.len() + 1;
        let index = session::ask_number(env, "What would you like?", count, "--create or --join")?;
        if let Some(choice) = choices.get(index) {
            return session::enter(env, daemon, choice, &args.entry).await;
        }
    }
    let default = "home".parse().ok();
    let name = session::ask_name(
        env,
        "Name of the new session",
        default,
        "a session name",
        "--create <name>",
    )?;
    create(env, daemon, &name, args).await
}

async fn create(
    env: &mut Env,
    daemon: &mut Daemon,
    name: &Label,
    args: &args::Setup,
) -> Result<(), CliError> {
    let machine = session::choose_machine(env, args.entry.machine.as_deref(), &[]).await?;
    let from_stdin = args.entry.password_stdin;
    if !from_stdin {
        env.note(
            "Other machines need the password once, to join. Several unrelated words work well.",
        );
    }
    let mut tries = TRIES;
    loop {
        let password = env.new_password(from_stdin)?;
        let request = Request::CreateSession {
            session: name.clone(),
            machine: machine.clone(),
            password,
        };
        match daemon.perform(env, &request).await {
            Err(CliError::Client(ClientError::Refused(failure)))
                if failure.code == "pair.password_too_short" && !from_stdin && tries > 1 =>
            {
                tries -= 1;
                env.warn(&failure);
            }
            result => return result.map(|_| ()),
        }
    }
}

async fn offer_pin(env: &mut Env, daemon: &mut Daemon) -> Result<(), CliError> {
    env.note(&format!("\nOptional: {}", pin::PURPOSE));
    if !env.agree("Set a PIN now?", false, "--no-pin")? {
        env.note("You can set one later with `murmur pin set`.");
        return Ok(());
    }
    // Setup itself has succeeded, so a problem is shown but not returned.
    match pin::choose_first(env, daemon).await {
        Ok(()) => env.note("The PIN is set."),
        Err(CliError::Interrupted) => return Err(CliError::Interrupted),
        Err(error) => env.warn(&error.failure()),
    }
    Ok(())
}

async fn ensure_daemon(env: &mut Env, args: &args::Setup) -> Result<Daemon, CliError> {
    let missing = match Daemon::connect(env).await {
        Err(error @ CliError::Client(ClientError::NotRunning)) => error,
        result => return result,
    };
    let (question, action) = if args.no_autostart {
        ("murmur is not running. Start it now?", Action::Start)
    } else {
        (
            "murmur is not running. Start it now and at every login?",
            Action::Enable,
        )
    };
    if !args.yes.yes {
        if !env.can_ask() {
            return Err(missing);
        }
        if !env.agree(question, true, "--yes")? {
            return Err(CliError::Declined);
        }
    }
    env.service.apply(action, env.system.as_mut())?;
    wait_for_daemon(env).await
}

/// Waits for a daemon that was just started.
pub async fn wait_for_daemon(env: &Env) -> Result<Daemon, CliError> {
    let deadline = Instant::now() + env.start_timeout;
    loop {
        match Daemon::connect(env).await {
            Err(CliError::Client(ClientError::NotRunning)) if Instant::now() < deadline => {
                sleep(Duration::from_millis(100)).await;
            }
            result => return result,
        }
    }
}

/// Setup has already succeeded here, so a problem is shown but not returned.
fn autostart(env: &mut Env, args: &args::Setup) -> Result<(), CliError> {
    if args.no_autostart {
        return Ok(());
    }
    let result = env.service.state(env.system.as_mut());
    let result = match result {
        Ok(state) if state.enabled => Ok(()),
        Ok(_) if args.yes.yes => env.service.apply(Action::Enable, env.system.as_mut()),
        Ok(_) if env.can_ask() => {
            if env.agree("Start murmur at every login?", true, "--yes")? {
                env.service.apply(Action::Enable, env.system.as_mut())
            } else {
                Ok(())
            }
        }
        Ok(_) => {
            env.note(
                "murmur does not start at login yet. Run `murmur service enable` to change that.",
            );
            Ok(())
        }
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        env.warn(&error.failure());
    }
    Ok(())
}
