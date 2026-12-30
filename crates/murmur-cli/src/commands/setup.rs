//! `murmur setup`: the guided first run. The daemon holds all progress, so
//! stopping at any point and running it again continues from there.

use murmur_client::ClientError;
use murmur_core::{Label, Named, check_name};
use murmur_proto::{Request, Secret, Status};

use super::{Outcome, background, doctor, look, members, network, pin, room, welcome};
use crate::{
    CliError, Env, args,
    check::{self, Check, Level, Repair},
    daemon::{Daemon, this_machine},
    talk::or_interrupted,
    text::clean,
};

const TRIES: usize = 3;
/// What setup goes through, in this order.
const STEPS: [&str; 4] = [
    "This machine",
    "Background service",
    "Your room",
    "A PIN (optional)",
];
/// The program itself does this one, after the room is there.
const LAST_STEP: &str = "Claude Code and hotkeys";

pub async fn run(env: &mut Env, args: args::Setup) -> Outcome {
    match steps(env, args).await {
        // Friendlier than an error, and it says how to go on.
        Err(error @ (CliError::Interrupted | CliError::Declined)) if env.draws() => {
            env.note(
                "\nStopped. What was done until here stays, and nothing else was changed. To go \
                 on, run `murmur setup` again.",
            );
            Err(CliError::Reported(Box::new(error)))
        }
        result => result,
    }
}

async fn steps(env: &mut Env, args: args::Setup) -> Outcome {
    let wanted = args.login_server.as_deref();
    if is_enrolled(env).await {
        if wanted.is_some() {
            network::ready(env, wanted, args.yes.yes).await?;
        }
    } else {
        welcome(env, args.yes.yes);
        env.step();
        requirements(env, wanted, args.yes.yes).await?;
        env.finished("This machine is ready for murmur.");
        env.step();
    }
    let mut daemon = background::ensure(env, &args).await?;
    env.finished("murmur runs in the background.");
    let mut status = daemon.status().await?;
    let mut is_new = false;
    match &status.room {
        Some(name) => {
            check_same(&args, name)?;
            // murmur was set up before, and only did not run.
            if env.has_plan() {
                env.step();
                entered(env, &status);
                env.step();
                env.finished("Nothing to do: the PIN belongs to the room, which is there already.");
            }
        }
        None => {
            env.step();
            let created = enroll(env, &mut daemon, &args).await?;
            is_new = created.is_some();
            status = daemon.status().await?;
            if let Some(net) = &status.net {
                env.note(&format!(
                    "\nThe room is on the net {net}. Only machines that you let onto this net \
                     can take part. `murmur net` shows and changes that."
                ));
            }
            if let Some(page) = status.web.as_ref().filter(|_| created.is_some()) {
                env.note(&format!(
                    "Your page for phones is on: {}. Pair a phone with `murmur web pair`, or turn \
                     the page off with `murmur web disable`.",
                    clean(page)
                ));
            }
            entered(env, &status);
            env.step();
            // One PIN covers the room, so only its first machine asks.
            let wants = !status.pin_set && !args.no_pin && !args.yes.yes && env.can_ask();
            if let Some(password) = created.filter(|_| wants) {
                offer_pin(env, &mut daemon, password).await?;
            } else if status.pin_set {
                env.finished("Your room has a PIN already. It is the same on every machine.");
            } else {
                env.finished("No PIN for now. `murmur pin set` sets one for the whole room.");
            }
        }
    }
    background::autostart(env, &args)?;
    if is_new && !args.yes.yes {
        members::after_creating(env, &mut daemon).await?;
        status = daemon.status().await?;
    }
    welcome::show(env, status)
}

/// What murmur is, and what comes now.
fn welcome(env: &mut Env, yes: bool) {
    const ABOUT: &str = "murmur connects your machines and the Claude agents on them: messages, \
                         files and a shared clipboard, encrypted and without a server in between. \
                         This takes about a minute.";
    if !env.can_ask() || yes {
        env.part("Welcome to murmur", ABOUT);
        return env.note("You can stop with Ctrl+C and run `murmur setup` again at any time.");
    }
    let mut steps = STEPS.to_vec();
    if env.more_follows {
        steps.push(LAST_STEP);
    }
    env.part("Welcome to murmur", ABOUT);
    env.note(match env.draws() {
        true => {
            "Choose with the arrow keys and Enter. Escape or Ctrl+C stops at any time. Nothing is \
             lost then: `murmur setup` goes on from there."
        }
        false => "You can stop with Ctrl+C and run `murmur setup` again at any time.",
    });
    env.plan(&steps);
}

fn entered(env: &mut Env, status: &Status) {
    if let (Some(room), Some(machine)) = (&status.room, this_machine(status)) {
        env.finished(&format!("This machine is {machine} in the room {room}."));
    }
}

/// A machine that is already set up needs no checks to be told so.
async fn is_enrolled(env: &Env) -> bool {
    let Ok(mut daemon) = Daemon::connect(env).await else {
        return false;
    };
    matches!(daemon.status().await, Ok(status) if status.room.is_some())
}

/// Checks the system before anything is changed, and offers to install and
/// connect Tailscale.
async fn requirements(env: &mut Env, wanted: Option<&str>, yes: bool) -> Result<(), CliError> {
    const ABOUT: &str = "Checking what murmur needs. Optional things can be missing; murmur then \
                         works without the part that is named.";
    match env.has_plan() {
        true => env.note(ABOUT),
        false => env.part("This machine", ABOUT),
    }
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

/// Without this, other machines do not find the room on this one.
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
    if env.draws() {
        env.busy("Checking this machine");
    }
    let mut checks = check::judge(&check::gather(env).await);
    if env.has_plan() && env.more_follows {
        // The last step offers it, so it is nothing to worry about here.
        checks.retain(|check| check.repair != Some(Repair::Plugin));
    }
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

/// Rerunning setup is fine, but not to ask for a different room.
fn check_same(args: &args::Setup, current: &Label) -> Result<(), CliError> {
    match args.create.as_ref().or(args.join.as_ref()) {
        Some(asked) if asked != current.as_str() => {
            Err(CliError::AlreadyJoined(current.to_string()))
        }
        _ => Ok(()),
    }
}

/// Returns the password if the room is a new one.
async fn enroll(
    env: &mut Env,
    daemon: &mut Daemon,
    args: &args::Setup,
) -> Result<Option<Secret>, CliError> {
    if let Some(name) = &args.create {
        let name = check_name(Named::Room, name)?;
        return create(env, daemon, &name, &args.entry, false)
            .await
            .map(Some);
    }
    if args.join.is_some() || args.through.is_some() {
        let (name, through) = (args.join.as_deref(), args.through.as_deref());
        let choice = room::find(env, daemon, name, through).await?;
        room::enter(env, daemon, &choice, &args.entry, false).await?;
        return Ok(None);
    }
    if !env.can_ask() {
        return Err(CliError::NeedsInput {
            what: "a room to create or join",
            flag: "--create <name> or --join <name>",
        });
    }
    env.concept(
        "Room",
        "the private group of your machines. The first machine creates it with a name and a \
         password, and the others join it with that password.",
    );
    if let Some(choice) = look::choose(env, daemon).await? {
        room::enter(env, daemon, &choice, &args.entry, false).await?;
        return Ok(None);
    }
    env.note(
        "\nYou create a new room here. Your other machines join it later: install murmur \
         there, and setup finds it.",
    );
    let default = "home".parse().ok();
    let name = room::ask_name(
        env,
        Named::Room,
        "Name of the new room",
        default,
        "a room name",
        "--create <name>",
    )?;
    create(env, daemon, &name, &args.entry, false)
        .await
        .map(Some)
}

pub async fn create(
    env: &mut Env,
    daemon: &mut Daemon,
    name: &Label,
    entry: &args::Entry,
    another: bool,
) -> Result<Secret, CliError> {
    let machine = room::choose_machine(env, entry.machine.as_deref(), &[]).await?;
    let from_stdin = entry.password_stdin;
    if !from_stdin {
        env.note(
            "\nChoose the room's password. You type it once on each machine that joins, and \
             murmur does not store it, so keep it somewhere safe. It needs at least 10 \
             characters; several unrelated words work well.",
        );
    }
    let mut tries = TRIES;
    loop {
        let password = env.new_password(from_stdin)?;
        let request = Request::CreateRoom {
            room: name.clone(),
            machine: machine.clone(),
            password: password.clone(),
            another,
        };
        if env.draws() {
            env.busy("Creating the room");
        }
        match or_interrupted(daemon.perform(env, &request)).await {
            Err(CliError::Client(ClientError::Refused(failure)))
                if failure.code == "pair.password_too_short" && !from_stdin && tries > 1 =>
            {
                tries -= 1;
                env.warn(&failure);
            }
            result => return result.map(|_| password),
        }
    }
}

/// `password` is that of the room, which the Human chose a moment ago.
async fn offer_pin(env: &mut Env, daemon: &mut Daemon, password: Secret) -> Result<(), CliError> {
    env.concept("PIN", pin::PURPOSE.trim_start_matches("A PIN "));
    env.weigh(
        &[
            "Agents that run commands cannot use murmur to approve their own messages, write as \
             you or change settings.",
            "One PIN covers every machine in the room.",
        ],
        &[
            "You type it for each such command in a terminal, and in the window again after 10 \
             minutes without input.",
            "You cannot allow a message from its notification.",
        ],
        "no, unless your agents run commands without asking you.",
    );
    if !env.agree("Set a PIN now?", false, "--no-pin")? {
        env.finished("No PIN for now. You can set one later with `murmur pin set`.");
        return Ok(());
    }
    // Setup itself has succeeded, so a problem is shown but not returned.
    match pin::choose_first(env, daemon, Some(password)).await {
        Ok(()) => env.note("The PIN is set for the whole room."),
        Err(CliError::Interrupted) => return Err(CliError::Interrupted),
        Err(error) => env.warn(&error.failure()),
    }
    Ok(())
}
