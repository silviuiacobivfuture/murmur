//! `murmur setup`: the guided first run. The daemon holds all progress, so
//! stopping at any point and running it again continues from there.

use std::time::Duration;

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::Request;
use tokio::time::{Instant, sleep};

use super::{Outcome, doctor, look, network, pin, session, welcome};
use crate::{
    CliError, Env, args,
    check::{self, Check, Level, Repair},
    daemon::Daemon,
    service::Action,
    text::clean,
};

const TRIES: usize = 3;

pub async fn run(env: &mut Env, args: args::Setup) -> Outcome {
    let wanted = args.login_server.as_deref();
    if is_enrolled(env).await {
        if wanted.is_some() {
            network::ready(env, wanted, args.yes.yes).await?;
        }
    } else {
        env.part(
            "Welcome to murmur",
            "murmur connects your machines and the Claude agents on them: messages, files and a \
             shared clipboard, encrypted and without a server in between. This takes about a \
             minute. You can stop with Ctrl+C and run `murmur setup` again at any time.",
        );
        requirements(env, wanted, args.yes.yes).await?;
    }
    let mut daemon = ensure_daemon(env, &args).await?;
    let mut status = daemon.status().await?;
    match &status.session {
        Some(name) => check_same(&args, name)?,
        None => {
            let created = enroll(env, &mut daemon, &args).await?;
            status = daemon.status().await?;
            if let Some(net) = &status.net {
                env.note(&format!(
                    "\nThe session is on the net {net}. Only machines that you let onto this net \
                     can take part. `murmur net` shows and changes that."
                ));
            }
            if let Some(page) = status.web.as_ref().filter(|_| created) {
                env.note(&format!(
                    "Your page for phones is on: {}. Pair a phone with `murmur web pair`, or turn \
                     the page off with `murmur web disable`.",
                    clean(page)
                ));
            }
            // One PIN covers the session, so only its first machine asks.
            if created && !status.pin_set && !args.no_pin && !args.yes.yes && env.can_ask() {
                offer_pin(env, &mut daemon).await?;
            }
        }
    }
    autostart(env, &args)?;
    welcome::show(env, status)
}

/// A machine that is already set up needs no checks to be told so.
async fn is_enrolled(env: &Env) -> bool {
    let Ok(mut daemon) = Daemon::connect(env).await else {
        return false;
    };
    matches!(daemon.status().await, Ok(status) if status.session.is_some())
}

/// Checks the system before anything is changed, and offers to install and
/// connect Tailscale.
async fn requirements(env: &mut Env, wanted: Option<&str>, yes: bool) -> Result<(), CliError> {
    env.part(
        "This machine",
        "Checking what murmur needs. Optional things can be missing; murmur then works without \
         the part that is named.",
    );
    let mut checks = examine(env).await;
    let others = |check: &Check| check.blocks() && check.repair != Some(Repair::Tailscale);
    // Nothing is worth installing if murmur cannot work here anyway.
    if !checks.iter().any(others) && network::ready(env, wanted, yes).await? {
        env.part("This machine", "Checking again.");
        checks = examine(env).await;
    }
    if !checks.iter().any(Check::blocks) {
        let blocked = |check: &Check| check.repair == Some(Repair::Firewall);
        if checks.iter().any(blocked) && !yes && env.can_ask() {
            firewall(env).await?;
        }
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

/// Without this, other machines do not find the session on this one.
async fn firewall(env: &mut Env) -> Result<(), CliError> {
    env.part(
        "This Mac's firewall",
        "It is on, and may keep your other machines from finding this one. murmur can add itself \
         to the programs that it lets through.",
    );
    env.weigh(
        &["Your other machines can find and reach this one."],
        &[
            "Other computers on your networks can reach murmur's port. murmur still turns away \
           every machine that does not prove who it is.",
        ],
        "yes. macOS asks for your password, which murmur does not see.",
    );
    if env.agree("Let murmur, and nothing else, through?", true, "--yes")? {
        match doctor::apply(env, Repair::Firewall).await {
            Ok(()) => env.note("The firewall lets murmur through."),
            Err(error) => env.warn(&error.failure()),
        }
    }
    Ok(())
}

/// Shows what needs attention.
async fn examine(env: &mut Env) -> Vec<Check> {
    let checks = check::judge(&check::gather(env).await);
    let attention: Vec<_> = checks
        .iter()
        .filter(|check| check.level != Level::Ok)
        .cloned()
        .collect();
    let good = checks.len() - attention.len();
    let look = env.err_look();
    env.note(
        &(check::view(&look, &attention) + &format!("{good} of {} are fine.\n", checks.len())),
    );
    checks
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

/// Returns whether the session is a new one.
async fn enroll(env: &mut Env, daemon: &mut Daemon, args: &args::Setup) -> Result<bool, CliError> {
    if let Some(name) = &args.create {
        let name = name.parse()?;
        create(env, daemon, &name, &args.entry, false).await?;
        return Ok(true);
    }
    if args.join.is_some() || args.through.is_some() {
        let (name, through) = (args.join.as_deref(), args.through.as_deref());
        let choice = session::find(env, daemon, name, through).await?;
        session::enter(env, daemon, &choice, &args.entry, false).await?;
        return Ok(false);
    }
    if !env.can_ask() {
        return Err(CliError::NeedsInput {
            what: "a session to create or join",
            flag: "--create <name> or --join <name>",
        });
    }
    env.part(
        "Your session",
        "A session is the private group of your machines. The first machine creates it with a \
         name and a password, and the others join it with that password.",
    );
    if let Some(choice) = look::choose(env, daemon).await? {
        session::enter(env, daemon, &choice, &args.entry, false).await?;
        return Ok(false);
    }
    let default = "home".parse().ok();
    let name = session::ask_name(
        env,
        "Name of the new session",
        default,
        "a session name",
        "--create <name>",
    )?;
    create(env, daemon, &name, &args.entry, false).await?;
    Ok(true)
}

pub async fn create(
    env: &mut Env,
    daemon: &mut Daemon,
    name: &Label,
    entry: &args::Entry,
    another: bool,
) -> Result<(), CliError> {
    let machine = session::choose_machine(env, entry.machine.as_deref(), &[]).await?;
    let from_stdin = entry.password_stdin;
    if !from_stdin {
        env.note(
            "\nChoose the session's password. You type it once on each machine that joins, and \
             murmur does not store it, so keep it somewhere safe. It needs at least 10 \
             characters; several unrelated words work well.",
        );
    }
    let mut tries = TRIES;
    loop {
        let password = env.new_password(from_stdin)?;
        let request = Request::CreateSession {
            session: name.clone(),
            machine: machine.clone(),
            password,
            another,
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
    env.part("A PIN (optional)", pin::PURPOSE);
    env.weigh(
        &[
            "Agents that run commands cannot use murmur to approve their own messages, write as \
             you or change settings.",
            "One PIN covers every machine in the session.",
        ],
        &[
            "You type it for each such command in a terminal, and in the window again after 10 \
             minutes without input.",
            "You cannot allow a message from its notification.",
        ],
        "no, unless your agents run commands without asking you.",
    );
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
        env.part(
            "Background service",
            "murmur works quietly in the background, so that messages and clips arrive even when \
             no window is open.",
        );
        env.weigh(
            &["Messages, clips and agents on this machine work without you starting anything."],
            &["One more small program runs all the time (about 20 MB of memory)."],
            "yes. `murmur service disable` turns it off again.",
        );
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
