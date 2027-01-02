//! `murmur setup`: the guided first run. The daemon holds all progress, so
//! stopping at any point and running it again continues from there.

use murmur_core::{Label, Named, check_name};
use murmur_proto::{Guide, SetupState, Status, Step};

use super::{
    Outcome, background, create, doctor, leading, login, look, members, network, permits, room,
    setup_log::met, welcome,
};
use crate::{
    CliError, Env, args,
    check::{self, Check, Level, Repair},
    daemon::{Daemon, this_machine},
    prompt::Offer,
    text::clean,
};

pub async fn run(env: &mut Env, args: args::Setup) -> Outcome {
    match steps(env, args).await {
        Err(error @ (CliError::Interrupted | CliError::Declined)) => {
            met(env, SetupState::Stopped);
            if !env.draws() {
                return Err(error);
            }
            // Friendlier than an error, and it says how to go on.
            env.note(
                "\nStopped. murmur keeps what is done until here, and changed nothing else. To go on, run `murmur setup` again.",
            );
            Err(CliError::Reported(Box::new(error)))
        }
        result => result,
    }
}

async fn steps(env: &mut Env, args: args::Setup) -> Outcome {
    let wanted = args.login_server.as_deref();
    // A person is there who can do what murmur leaves to them.
    let waits = env.can_ask() && !env.json && !args.yes.yes;
    let before = enrolled(env).await;
    let mut net = None;
    if let Some(status) = &before {
        if let Some(room) = &status.room {
            check_same(&args, room)?;
        }
        if wanted.is_some() {
            network::ready(env, wanted, waits).await?;
        }
    } else {
        welcome(env, args.yes.yes);
        env.step();
        net = requirements(env, wanted, waits).await?;
    }
    let mut daemon = background::ensure(env, &args).await?;
    background::autostart(env, &args)?;
    env.finished("This machine is on the net, and murmur runs in the background.");
    if before.is_none() {
        env.step();
    } else if waits && before.as_ref().is_some_and(is_unfinished) {
        // The first two steps are done, so it goes on at the last one.
        env.plan(&Step::FIRST.map(Step::title));
        env.past(2);
    }
    let mut status = daemon.status().await?;
    let mut is_new = false;
    match &status.room {
        // murmur was set up before. It only did not run, or setup was stopped.
        Some(name) => check_same(&args, name)?,
        None => {
            if net == Some(SetupState::NoInternet) {
                let words = SetupState::NoInternet.words();
                env.note(&format!("{} {}", words.what, words.why));
            }
            is_new = enroll(env, &mut daemon, &args).await?;
            status = daemon.status().await?;
            met(env, SetupState::InRoom);
            about_room(env, &status, is_new);
        }
    }
    entered(env, &status);
    if !args.yes.yes {
        leading::tell_starts(env, &mut daemon, &status).await?;
    }
    let has_others = status.machines.iter().any(|machine| !machine.is_this);
    if !args.yes.yes && has_others {
        permits::offer(env, &mut daemon, &status).await?;
    }
    if !env.more_follows {
        // Otherwise the program goes on with it, which knows the plugin of Claude Code.
        env.step();
        if is_new && !args.yes.yes {
            members::after_creating(env, &mut daemon).await?;
            status = daemon.status().await?;
        }
    }
    welcome::show(env, status)
}

/// What came with the room, and how to change it.
fn about_room(env: &mut Env, status: &Status, is_new: bool) {
    if let Some(net) = &status.net {
        env.note(&format!(
            "\nThe room is on the net {net}. Only machines that you let onto this net can take \
             part. `murmur net` shows and changes that."
        ));
    }
    if let Some(page) = status.web.as_ref().filter(|_| is_new) {
        env.note(&format!(
            "Your page for phones is on: {}. `murmur web phone` shows it to a phone. Or turn \
             the page off with `murmur web disable`.",
            clean(page)
        ));
    }
    // One PIN covers the room, so only its first machine asks.
    if !is_new && env.has_plan() {
        env.note(match status.pin_set {
            true => "Your room has a PIN already. It is the same on every machine.",
            false => "No PIN for now. `murmur pin set` sets one for the whole room.",
        });
    }
}

/// Whether no agent answered yet.
fn is_unfinished(status: &Status) -> bool {
    Guide::of(status).is_some_and(|guide| !guide.is_ready)
}

/// What murmur is, and what comes now.
fn welcome(env: &mut Env, yes: bool) {
    const ABOUT: &str = "murmur connects your machines and the Claude agents on them: messages, \
                         files and a shared clipboard, encrypted and without a server in between. \
                         Setup has three steps, and ends with the first answer of an agent.";
    if !env.can_ask() || yes {
        env.part("Welcome to murmur", ABOUT);
        return env.note("You can stop with Ctrl+C and run `murmur setup` again at any time.");
    }
    env.part("Welcome to murmur", ABOUT);
    env.note(match env.draws() {
        true => {
            "Choose with the arrow keys and Enter. Escape or Ctrl+C stops at any time. Nothing is \
             lost then: `murmur setup` goes on from there."
        }
        false => "You can stop with Ctrl+C and run `murmur setup` again at any time.",
    });
    env.plan(&Step::FIRST.map(Step::title));
}

fn entered(env: &mut Env, status: &Status) {
    if let (Some(room), Some(machine)) = (&status.room, this_machine(status)) {
        env.finished(&format!("This machine is {machine} in the room {room}."));
    }
}

/// A machine that is already set up needs no checks to be told so.
async fn enrolled(env: &Env) -> Option<Status> {
    let mut daemon = Daemon::connect(env).await.ok()?;
    let status = daemon.status().await.ok()?;
    status.room.is_some().then_some(status)
}

/// Checks the system before anything is changed, and waits until this machine is on the
/// net. How it is on the net then.
async fn requirements(
    env: &mut Env,
    wanted: Option<&str>,
    waits: bool,
) -> Result<Option<SetupState>, CliError> {
    const ABOUT: &str = "Checking what murmur needs. Optional things can be missing; murmur then \
                         works without the part that is named.";
    match env.has_plan() {
        true => env.note(ABOUT),
        false => env.part("This machine", ABOUT),
    }
    let mut checks = examine(env).await;
    let is_net = |check: &Check| check.code.is_some_and(|code| code.starts_with("tailnet."));
    let has_others = checks.iter().any(|check| check.blocks() && !is_net(check));
    let mut net = None;
    // Nothing is worth a wait if murmur cannot work here anyway.
    if !has_others {
        let was_missing = checks.iter().any(Check::blocks);
        net = network::ready(env, wanted, waits).await?;
        if was_missing && net.is_some_and(SetupState::is_on_net) {
            checks = examine(env).await;
        }
    }
    let refused = |check: &Check| check.code == Some("system.folder_blocked");
    if checks.iter().any(refused) {
        met(env, SetupState::NoRights);
    }
    if !checks.iter().any(Check::blocks) {
        let blocked = |check: &Check| check.repair == Some(Repair::Firewall);
        if checks.iter().any(blocked) && waits {
            firewall(env).await?;
        }
        return Ok(net);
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
            "Other machines on your networks can reach murmur's port. murmur still turns away \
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

/// Looks for the Human's other machines, and offers to log in there. Whether this one is
/// in a room then, or will be.
async fn log_in(env: &mut Env, daemon: &mut Daemon, args: &args::Setup) -> Result<bool, CliError> {
    if daemon.login_info().await?.has_password {
        return Ok(false);
    }
    let Some(way) = login::find(env, daemon, None).await? else {
        return Ok(false);
    };
    env.note(&format!(
        "\nmurmur runs on other machines of yours already: {}.",
        login::names(&way.machines)
    ));
    let offers = [
        Offer::new(
            "Log in with your murmur password",
            "This machine becomes one of yours, and you choose its rooms.",
        ),
        Offer::new(
            "Stay apart",
            "With another password. The machines above do not see this one.",
        ),
    ];
    if env.choose("What would you like?", &offers, FLAG)? == 1 {
        return Ok(false);
    }
    let name = args.entry.machine.as_deref();
    let password = login::become_own(env, daemon, &way, (name, None)).await?;
    let count = login::rooms(env, daemon, &password, None).await?;
    if count > 0 && daemon.status().await?.room.is_none() {
        // It comes in later, and setup has no room to go on with.
        env.note("Run `murmur setup` again once one of those machines is on.");
        return Err(CliError::Declined);
    }
    Ok(count > 0)
}

const FLAG: &str = "--create <name>, or --join <name>";

/// Whether the room is a new one.
async fn enroll(env: &mut Env, daemon: &mut Daemon, args: &args::Setup) -> Result<bool, CliError> {
    // As before, `--yes` means no PIN unless a flag asks for one.
    let chosen = args::Protection {
        no_pin: args.protection.no_pin || args.yes.yes && !args.protection.default_pin,
        ..args.protection
    };
    let protection = (&args.entry, &chosen);
    if let Some(name) = &args.create {
        let name = check_name(Named::Room, name)?;
        create::room(env, daemon, &name, protection, false, !args.yes.yes).await?;
        return Ok(true);
    }
    if args.join.is_some() || args.through.is_some() {
        let (name, through) = (args.join.as_deref(), args.through.as_deref());
        if let Some(true) = room::own(env, daemon, (name, through), &args.entry).await? {
            return Ok(false);
        }
        let choice = room::find(env, daemon, name, through).await?;
        room::enter(env, daemon, &choice, &args.entry, false).await?;
        return Ok(false);
    }
    if !env.can_ask() {
        return Err(CliError::NeedsInput {
            what: "a room to create or join",
            flag: "--create <name> or --join <name>",
        });
    }
    env.concept(
        "Room",
        "where your agents work together, on one machine or several. The first machine creates \
         it. The others see it once you log in on them.",
    );
    if log_in(env, daemon, args).await? {
        return Ok(false);
    }
    if let Some(choice) = look::choose(env, daemon).await? {
        room::enter(env, daemon, &choice, &args.entry, false).await?;
        return Ok(false);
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
    create::room(env, daemon, &name, protection, false, !args.yes.yes).await?;
    Ok(true)
}
