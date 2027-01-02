//! `murmur update`: checks for, installs and rolls back releases.

mod after;
mod back;

use std::{
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
    time::{Duration, Instant},
};

use clap::{Arg, ArgAction, ArgMatches, Command};
use murmur_cli::{Env, exit};
use murmur_client::Client;
use murmur_proto::{Failure, LocalAsk, Release, Reply, Request, UpdateAnswer};
use murmur_update::{Outcome as Updated, Progress, Service, Source, Updater, Version};
use serde_json::{Value, json};
use tokio::{runtime::Handle, task::spawn_blocking, time::timeout};

use crate::{Outcome, failure, settings, spread};

const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
/// The minisign key that signs releases, as in the install scripts.
const PUBLIC_KEY: &str = "RWSyy94YEqK7ZaHuxy2W7BIJSAz7RujQVS2+YPm9JLaWyKiNJDVbXKbM";
/// Starting includes opening the storage and finding the network.
const START: Duration = Duration::from_secs(30);
const ANSWER: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(100);

/// What cannot be combined with an answer.
const OTHERS: [&str; 5] = ["check", "rollback", "everywhere", "machine", "version"];

pub fn command() -> Command {
    let flag = |name: &'static str| Arg::new(name).long(name).action(ArgAction::SetTrue);
    Command::new("update")
        .about("Install the newest murmur, or go back to the previous one")
        .arg(flag("check").help("Only say whether there is a newer version"))
        .arg(
            flag("rollback")
                .conflicts_with_all(["check", "version"])
                .help("Return to the version before the last update"),
        )
        .arg(
            flag("everywhere")
                .conflicts_with_all(["check", "rollback", "version", "machine"])
                .help("Update every machine in the room"),
        )
        .arg(
            Arg::new("machine")
                .long("machine")
                .value_name("NAME")
                .action(ArgAction::Append)
                .conflicts_with_all(["check", "rollback", "version"])
                .help("Update this machine, from here"),
        )
        .arg(
            flag("later")
                .conflicts_with_all(OTHERS)
                .help("Ask about the version that is offered now again in a day"),
        )
        .arg(
            flag("skip")
                .conflicts_with_all(OTHERS)
                .conflicts_with("later")
                .help("Leave out the version that is offered now"),
        )
        .arg(
            settings::on_argument()
                .requires("rollback")
                .help("Go back on this machine of yours instead of here"),
        )
        .arg(
            flag("yes")
                .short('y')
                .requires("rollback")
                .help("Go back without asking"),
        )
        .arg(flag(spread::ASKED).hide(true))
        .arg(
            Arg::new("version")
                .long("version")
                .value_name("VERSION")
                .conflicts_with("check")
                .help("Install this version, which may be an older one"),
        )
}

/// Before the daemon ends for it.
pub fn can_roll_back() -> Result<(), Failure> {
    let program = std::env::current_exe().map_err(|error| no_program(&error))?;
    let updater = updater(&program).map_err(|error| failure(&error))?;
    updater.can_roll_back().map_err(|error| failure(&error))
}

fn no_program(error: &std::io::Error) -> Failure {
    Failure {
        code: "update.io".into(),
        message: "murmur could not find its own program file".into(),
        why: error.to_string(),
        fix: "install murmur again with the install script".into(),
    }
}

/// For another machine of the Human, which says first what happens.
async fn roll_back_there(mut env: Env, sure: bool) -> Outcome {
    env.sure = sure;
    let request = Request::Local(LocalAsk::Rollback);
    let reply = murmur_cli::ask(&mut env, &request).await?;
    let place = env.on.as_ref().map_or(String::new(), ToString::to_string);
    let shown = match env.json {
        true => env.print_json(&reply),
        false => env.print(&format!(
            "{place} goes back now. `murmur machines` shows its version when it is there again."
        )),
    };
    shown.map(|()| exit::OK).map_err(|error| failure(&error))
}

pub async fn run(matches: ArgMatches) -> Outcome {
    // The daemon only starts one after the Human said yes.
    if !matches.get_flag("check") && !matches.get_flag(spread::ASKED) {
        murmur_cli::not_for_agents(&Env::real())?;
    }
    if let Some(there) = settings::on(&matches).await? {
        return roll_back_there(there, matches.get_flag("yes")).await;
    }
    let machines: Vec<String> = matches
        .get_many("machine")
        .unwrap_or_default()
        .cloned()
        .collect();
    if matches.get_flag("everywhere") || !machines.is_empty() {
        return Ok(murmur_cli::update_machines(&mut Env::real(), machines).await);
    }
    for (name, answer) in [("later", UpdateAnswer::Later), ("skip", UpdateAnswer::Skip)] {
        if matches.get_flag(name) {
            return Ok(murmur_cli::answer_update(&mut Env::real(), answer).await);
        }
    }
    let asked = matches.get_flag(spread::ASKED);
    let result = install(matches).await;
    if asked {
        let left = result.as_ref().map(|(_, left)| left.clone());
        spread::tell(left.unwrap_or_else(|failure| Some(failure.clone()))).await;
    }
    result.map(|(code, _)| code)
}

fn updater(program: &Path) -> Result<Updater, murmur_update::UpdateError> {
    let source = Source {
        base_url: RELEASES.into(),
        public_key: PUBLIC_KEY.into(),
    };
    Updater::new(source, env!("CARGO_PKG_VERSION"), program)
}

/// Looks for new versions, for the daemon. `None` where murmur does not update
/// itself: a package manager installed it, or it was just built.
pub fn checker() -> Option<murmur_daemon::Checker> {
    let program = std::env::current_exe().ok()?;
    murmur_update::installed_files(&program).ok()?;
    Some(std::sync::Arc::new(newest))
}

/// The newest release. Reads the signed list, and sends nothing
/// but the request for it.
fn newest() -> Result<Release, Failure> {
    // Only installing needs to know where the program is.
    let latest = updater(Path::new("murmur")).and_then(|updater| updater.check());
    let latest = latest.map_err(|error| failure(&error))?;
    Ok(Release {
        version: latest.version.to_string(),
        notes: latest.notes,
    })
}

/// Also what went wrong after the program was replaced.
async fn install(matches: ArgMatches) -> Result<(u8, Option<Failure>), Failure> {
    let json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    let program = std::env::current_exe().map_err(|error| no_program(&error))?;
    let current = env!("CARGO_PKG_VERSION");
    let updater = updater(&program).map_err(|error| failure(&error))?;

    if matches.get_flag("check") {
        let latest = blocking(move || updater.check()).await?;
        let version = &latest.version;
        let text = if latest.newer {
            format!("murmur {version} is available. Install it with `murmur update`.")
        } else {
            format!("murmur {current} is the newest version.")
        };
        let facts = json!({
            "current": current, "latest": version.to_string(), "newer": latest.newer,
        });
        show(json, &text, &facts);
        return Ok((exit::OK, None));
    }

    if matches.get_flag("rollback") {
        back::warn(&mut Env::real(), &program, matches.get_flag("yes")).await?;
    }
    // Stopping halfway is safe, but would leave the rest for the next update.
    let ignoring = tokio::spawn(async {
        while tokio::signal::ctrl_c().await.is_ok() {
            eprintln!("\nPlease wait, murmur is replacing its own program.");
        }
    });
    let wanted = matches.get_one::<String>("version").cloned();
    let back = matches.get_flag("rollback");
    let runtime = Handle::current();
    let result = blocking(move || {
        let mut daemon = Daemon::new(&program, runtime);
        let result = if back {
            updater.roll_back(&mut daemon)
        } else {
            updater.install(wanted.as_deref(), &mut daemon)
        };
        daemon.end_line();
        result.map(|updated| (updated, daemon.program))
    })
    .await;
    ignoring.abort();
    let (updated, program) = result?;
    let mut left = None;
    match updated {
        Updated::UpToDate(version) => show(
            json,
            &format!("murmur {version} is already installed."),
            &json!({ "from": version.to_string(), "to": version.to_string() }),
        ),
        Updated::Changed { from, to } => {
            show(
                json,
                &format!(
                    "murmur {to} is installed. Return to {from} with `murmur update --rollback`."
                ),
                &json!({ "from": from.to_string(), "to": to.to_string() }),
            );
            if back {
                eprintln!(
                    "Machines with another version keep what they have for this one, and this one \
                     what it has for them. Go back on all of them, or update this one again."
                );
            }
            left = after::finish(&program, &to).await;
        }
    }
    Ok((exit::OK, left))
}

fn show(json: bool, text: &str, facts: &Value) {
    if json {
        println!("{facts}");
    } else {
        println!("{text}");
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, murmur_update::UpdateError> + Send + 'static,
) -> Result<T, Failure> {
    let result = spawn_blocking(work).await.map_err(|error| Failure {
        code: "update.io".into(),
        message: "the update stopped unexpectedly".into(),
        why: error.to_string(),
        fix: "run `murmur update` again, which also completes a half-finished one".into(),
    })?;
    result.map_err(|error| failure(&error))
}

/// Runs another copy of murmur and returns what it printed, if it succeeded.
fn murmur(program: &Path, arguments: &[&str]) -> Option<Vec<u8>> {
    let output = Process::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

pub(crate) async fn running_version() -> Option<String> {
    let ask = async {
        let mut client = Client::connect(&murmur_client::default_path()).await.ok()?;
        match client.request(&Request::Status).await.ok()? {
            Reply::Status(status) => Some(status.version),
            _ => None,
        }
    };
    timeout(ANSWER, ask).await.ok().flatten()
}

struct Daemon {
    /// The path of the installed program. The running program's own path no
    /// longer names it once the files have been swapped.
    program: PathBuf,
    /// Seen before anything changes, as a broken version also stops it.
    in_service: bool,
    runtime: Handle,
    terminal: bool,
    /// A line on the terminal that the next one replaces.
    open_line: bool,
}

impl Daemon {
    fn new(program: &Path, runtime: Handle) -> Self {
        let state = murmur(program, &["service", "status", "--json"]);
        let state = state.and_then(|json| serde_json::from_slice::<Value>(&json).ok());
        Self {
            program: program.into(),
            in_service: state.is_some_and(|state| state["service"]["running"] == true),
            runtime,
            terminal: std::io::stderr().is_terminal(),
            open_line: false,
        }
    }

    fn end_line(&mut self) {
        if std::mem::take(&mut self.open_line) {
            eprintln!();
        }
    }
}

impl Service for Daemon {
    fn confirm(&mut self, program: &Path, version: &Version) -> Result<(), String> {
        self.program = program.into();
        if !self.in_service {
            return Ok(());
        }
        if murmur(program, &["service", "restart"]).is_none() {
            return Err("the service could not be restarted".into());
        }
        let started = Instant::now();
        let mut seen = None;
        while started.elapsed() < START {
            seen = self.runtime.block_on(running_version()).or(seen);
            if seen.as_ref() == Some(&version.to_string()) {
                return Ok(());
            }
            std::thread::sleep(PAUSE);
        }
        Err(seen.map_or_else(
            || "the service did not answer in time".into(),
            |seen| format!("the service still answers as version {seen}"),
        ))
    }

    fn progress(&mut self, progress: Progress) {
        if !self.terminal {
            return;
        }
        let megabytes = |bytes: u64| bytes / 1_000_000;
        let text = match progress {
            Progress::Downloading { done, total } => {
                let total = total.map(|total| format!(" of {}", megabytes(total)));
                format!(
                    "Downloading: {}{} MB",
                    megabytes(done),
                    total.unwrap_or_default()
                )
            }
            Progress::Installing => "Installing".into(),
            Progress::Confirming => "Checking that the new version works".into(),
            Progress::Restoring => "Putting the old version back".into(),
        };
        // Clears what a longer line before it left behind.
        eprint!("\r{text}\x1b[K");
        let _ = std::io::stderr().flush();
        self.open_line = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_install_scripts_use_the_same_address_and_key() {
        let repository = RELEASES
            .trim_start_matches("https://github.com/")
            .trim_end_matches("/releases");
        let shell = include_str!("../../../scripts/install.sh");
        assert!(shell.contains(&format!("\nREPOSITORY={repository}\n")));
        assert!(shell.contains(&format!("\nPUBLIC_KEY={PUBLIC_KEY}\n")));
        let windows = include_str!("../../../scripts/install.ps1");
        assert!(windows.contains(&format!("$Repository = '{repository}'")));
        assert!(windows.contains(&format!("$PublicKey = '{PUBLIC_KEY}'")));
    }
}
