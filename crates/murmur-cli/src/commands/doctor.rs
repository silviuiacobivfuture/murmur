//! `murmur doctor`: every layer from the system to the other machines.

use murmur_client::ClientError;
use murmur_proto::{Failure, LocalAsk, PlaneInfo, Status};

use super::{Outcome, background, keys, network, password, success, there, versions};
use crate::{
    CliError, Env, args,
    check::{self, Check, Level, Repair},
    daemon::Daemon,
    error::exit,
    explain,
    service::Action,
    text::{clean, count},
};

pub async fn run(env: &mut Env, args: args::Doctor) -> Outcome {
    there::set(env, args.on.on).await?;
    if env.on.is_some() {
        env.sure = args.yes;
        let ask = if args.fix {
            LocalAsk::Repair
        } else {
            LocalAsk::Check
        };
        return there::local(env, ask).await;
    }
    if args.fix && !args.yes && !env.can_ask() {
        return Err(CliError::NeedsInput {
            what: "your confirmation for each change",
            flag: "--fix --yes",
        });
    }
    let mut checks = examine(env).await;
    if args.fix {
        if !env.json {
            let text = check::view(&env.look(), &checks);
            env.print(&(text + "\n"))?;
        }
        if !repair(env, &checks, args.yes).await? {
            return finish(env, &checks, false);
        }
        checks = examine(env).await;
    }
    finish(env, &checks, true)
}

fn finish(env: &mut Env, checks: &[Check], show: bool) -> Outcome {
    let number = |level| checks.iter().filter(|check| check.level == level).count();
    let (problems, warnings) = (number(Level::Problem), number(Level::Warning));
    if env.json {
        env.print_json(&serde_json::json!({ "checks": checks }))?;
    } else {
        let mut text = String::new();
        if show {
            text = check::view(&env.look(), checks) + "\n";
        }
        text += &match (problems, warnings) {
            (0, 0) => "Everything works.".to_owned(),
            (0, _) => format!("No problems, {}.", count(warnings, "warning", "warnings")),
            _ => format!(
                "{} and {}.",
                count(problems, "problem", "problems"),
                count(warnings, "warning", "warnings")
            ),
        };
        let fixable = checks.iter().any(|check| check.repair.is_some());
        if show && fixable {
            text += " murmur can fix some of this: run `murmur fix`.";
        }
        env.print(&text)?;
    }
    Ok(if problems > 0 { exit::FAILED } else { exit::OK })
}

pub async fn examine(env: &mut Env) -> Vec<Check> {
    let mut checks = check::judge(&check::gather(env).await);
    let status = match Daemon::connect(env).await {
        Ok(mut daemon) => daemon.status().await,
        Err(error) => Err(error),
    };
    checks.push(daemon(&status));
    checks.push(service(env));
    let keys = (env.hotkeys)(status.is_ok());
    checks.extend(keys.iter().flat_map(check::hotkeys));
    if let Ok(status) = &status {
        checks.push(room(status));
        checks.extend(status.problems.iter().map(reported));
        if status.room.is_some() {
            checks.push(peers(status));
            checks.push(versions::check(status));
            checks.push(pin(status));
            checks.extend(password::check(&env.look(), status));
            checks.push(web(status));
            checks.extend(status.plane.as_ref().map(|it| plane(status, it)));
            checks.extend(super::ssh::examine(env, status).await);
            checks.extend(super::sounds::examine(env).await);
        }
    } else {
        for name in ["Room", "Machines"] {
            checks.push(Check {
                level: Level::Warning,
                ..Check::bad(
                    name,
                    "daemon.not_running",
                    "not checked, because the daemon does not answer",
                    "fix the daemon first, then run `murmur doctor` again",
                )
            });
        }
    }
    checks
}

fn daemon(status: &Result<Status, CliError>) -> Check {
    const NAME: &str = "Daemon";
    match status {
        Ok(status) if status.version != env!("CARGO_PKG_VERSION") => Check::warning(
            NAME,
            "daemon.outdated",
            format!(
                "it runs version {}, and this command is {}",
                status.version,
                env!("CARGO_PKG_VERSION")
            ),
            "changes in the newer version",
            "murmur service restart",
        )
        .repaired_by(Repair::RestartService),
        Ok(status) => Check::ok(NAME, true, format!("running version {}", status.version)),
        Err(error) => {
            let failure = error.failure();
            let found = format!("{}: {}", failure.message, failure.why);
            // Codes of the daemon itself are not known here.
            let code = match error {
                CliError::Client(error) => murmur_core::Diagnostic::code(error),
                other => murmur_core::Diagnostic::code(other),
            };
            // Sending people back to this command would not help them.
            let fix = if failure.fix.contains("murmur doctor") {
                "murmur service restart".into()
            } else {
                failure.fix
            };
            let check = Check::bad(NAME, code, found, fix);
            if *error == CliError::Client(ClientError::NotRunning) {
                check.repaired_by(Repair::EnableService)
            } else if code == "daemon.path_too_long" {
                check
            } else {
                check.repaired_by(Repair::RestartService)
            }
        }
    }
}

fn service(env: &mut Env) -> Check {
    const NAME: &str = "Autostart";
    match env.service.state(env.system.as_mut()) {
        // Reported once already, as a requirement.
        Err(_) => Check::warning(
            NAME,
            "service.unsupported",
            "there is no service manager",
            "murmur does not start at login",
            "start `murmur daemon` from your own startup script",
        ),
        Ok(state) if !state.enabled => Check::warning(
            NAME,
            "service.not_enabled",
            "murmur does not start at login",
            "messages do not arrive after a restart until you start murmur",
            "murmur service enable",
        )
        .repaired_by(Repair::EnableService),
        Ok(state) if state.outdated => Check::warning(
            NAME,
            "service.outdated",
            "the service file belongs to another murmur version or location",
            "the wrong murmur may start at the next login",
            "murmur service restart",
        )
        .repaired_by(Repair::RestartService),
        Ok(state) => Check::ok(NAME, false, format!("at login; now {}", state.detail)),
    }
}

fn room(status: &Status) -> Check {
    match &status.room {
        Some(name) => Check::ok("Room", true, name.as_str()),
        None => Check::warning(
            "Room",
            "room.none",
            "this machine is not in a room",
            "nothing can be sent or received",
            "murmur setup",
        ),
    }
}

/// What the daemon itself noticed, such as that this machine was removed.
/// It is only told, so nothing is broken.
const NEWS: &str = "agent.name_freed";

fn reported(problem: &Failure) -> Check {
    let found = format!("{}: {}", problem.message, problem.why);
    Check {
        level: match problem.code == NEWS {
            true => Level::Warning,
            false => Level::Problem,
        },
        fix: Some(problem.fix.clone()),
        code: explain::find(&problem.code).map(|known| known.code),
        ..Check::ok("Reported", true, found)
    }
}

fn peers(status: &Status) -> Check {
    const NAME: &str = "Machines";
    let others: Vec<_> = status.machines.iter().filter(|m| !m.is_this).collect();
    let away: Vec<_> = others
        .iter()
        .filter(|machine| !machine.online)
        .map(|machine| machine.name.as_str())
        .collect();
    if others.is_empty() {
        Check::warning(
            NAME,
            "machine.alone",
            "this is the only machine in the room",
            "there is nothing to exchange with yet",
            "run `murmur setup` on another machine",
        )
    } else if away.is_empty() {
        let online = count(others.len(), "other machine is", "other machines are");
        Check::ok(NAME, false, format!("{online} online"))
    } else {
        Check::warning(
            NAME,
            "net.unreachable",
            format!("not reachable: {}", away.join(", ")),
            "messages for them wait here until they return",
            "if they should be online, run `murmur fix` there",
        )
    }
}

/// Information only: a PIN is a choice, so its absence is not a warning.
fn pin(status: &Status) -> Check {
    let found = if status.pin_set {
        "set; your own actions need it"
    } else {
        "not set; `murmur pin set` stops agents with shell access from simply acting as you"
    };
    Check::ok("PIN", false, found)
}

/// The state of single phones belongs to `murmur web`: an idle one is no fault.
fn web(status: &Status) -> Check {
    let found = if status.web.is_some() {
        "on; if a phone cannot open it, `murmur web` says why"
    } else if status.roles.page_url.is_some() {
        "on another machine, since only the main one serves it"
    } else {
        "off; `murmur web pair` turns it on and connects a phone"
    };
    Check::ok("Web page", false, found)
}

/// Only if it is connected, since most rooms have none.
fn plane(status: &Status, plane: &PlaneInfo) -> Check {
    let address = clean(&plane.address);
    // What the daemon reports itself is listed already.
    let is_listed = |problem: &&Failure| !status.problems.contains(problem);
    match plane.problem.as_ref().filter(is_listed) {
        Some(problem) => reported(problem),
        None => Check::ok("Plane", false, format!("connected to {address}")),
    }
}

/// Offers each change once. Returns whether anything was changed.
pub async fn repair(env: &mut Env, checks: &[Check], yes: bool) -> Result<bool, CliError> {
    let mut done: Vec<Repair> = Vec::new();
    let mut changed = false;
    for repair in checks.iter().filter_map(|check| check.repair) {
        // Enabling also starts, so both are never needed.
        let covered = done.contains(&repair)
            || (repair == Repair::RestartService && done.contains(&Repair::EnableService));
        if covered {
            continue;
        }
        done.push(repair);
        let question = match repair {
            Repair::AllowIncoming => {
                "Let other machines connect (tailscale set --shields-up=false)?"
            }
            Repair::Firewall => {
                "Let murmur, and nothing else, through this Mac's firewall? macOS asks for your \
                 password, which murmur does not see."
            }
            Repair::Plugin => {
                "Add murmur to Claude Code, so that a session can join with /murmur (murmur \
                 plugin install)?"
            }
            Repair::Hotkeys => {
                "Set up the keys to copy and paste between machines (murmur hotkeys install)?"
            }
            Repair::ReloadI3 => "Have i3 load the keys of murmur (i3-msg reload)?",
            Repair::EnableService => "Start murmur now and at every login (murmur service enable)?",
            Repair::RestartService => "Restart murmur (murmur service restart)?",
            Repair::Tailscale => {
                if yes || !env.can_ask() {
                    env.note(
                        "Installing Tailscale and choosing its network needs your own answers: \
                         run `murmur setup`, or `murmur doctor --fix` without --yes.",
                    );
                    continue;
                }
                match network::ready(env, None, false).await {
                    Ok(done) => changed |= done,
                    Err(CliError::Interrupted) => return Err(CliError::Interrupted),
                    Err(error) => env.warn(&error.failure()),
                }
                continue;
            }
        };
        if !yes && !env.agree(question, false, "--yes")? {
            continue;
        }
        match apply(env, repair).await {
            Ok(()) => {
                changed = true;
                let line = success(env, "Done.");
                env.note(&line);
            }
            Err(error) => env.warn(&error.failure()),
        }
    }
    if done.is_empty() {
        env.note("There is nothing murmur can fix by itself.");
    }
    Ok(changed)
}

pub async fn apply(env: &mut Env, repair: Repair) -> Result<(), CliError> {
    match repair {
        // Has asked and acted already.
        Repair::Tailscale => Ok(()),
        Repair::AllowIncoming => {
            let program = env.tailscale.clone();
            let ran = env.system.run(&program, &["set", "--shields-up=false"]);
            match ran {
                Ok(ran) if ran.success => Ok(()),
                Ok(ran) => Err(CliError::SettingFailed(ran.stderr.trim().into())),
                Err(error) => Err(CliError::SettingFailed(error.to_string())),
            }
        }
        Repair::Firewall => {
            let program = env.service.program.to_string_lossy().into_owned();
            for change in ["--add", "--unblockapp"] {
                let args = [check::FIREWALL, change, &program];
                if !env.system.attach("sudo", &args).unwrap_or(false) {
                    return Err(CliError::FirewallFailed);
                }
            }
            // A running service keeps the old decision.
            if Daemon::connect(env).await.is_ok() {
                env.service.apply(Action::Restart, env.system.as_mut())?;
                background::wait(env).await?;
            }
            Ok(())
        }
        Repair::Plugin => {
            let program = env.service.program.to_string_lossy().into_owned();
            match env.system.run(&program, &["plugin", "install"]) {
                Ok(ran) if ran.success => {
                    env.has_plugin = true;
                    Ok(())
                }
                Ok(ran) => Err(CliError::PluginFailed(ran.stderr.trim().into())),
                Err(error) => Err(CliError::PluginFailed(error.to_string())),
            }
        }
        Repair::Hotkeys => {
            let program = env.service.program.to_string_lossy().into_owned();
            keys::repair(env, &program, &["hotkeys", "install"])
        }
        Repair::ReloadI3 => keys::repair(env, "i3-msg", &["-q", "reload"]),
        Repair::EnableService | Repair::RestartService => {
            let action = if repair == Repair::EnableService {
                Action::Enable
            } else {
                Action::Restart
            };
            env.service.apply(action, env.system.as_mut())?;
            background::wait(env).await.map(|_| ())
        }
    }
}
