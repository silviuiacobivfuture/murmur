//! `murmur daemon`.

use std::{sync::OnceLock, time::Duration};

use clap::{Arg, ArgMatches, Command};
use murmur_cli::exit;
use murmur_daemon::{Config, Network, PORT};
use murmur_desktop::hotkeys::Place;
use murmur_proto::{ClaudeThere, Tools};

use crate::{Outcome, begin, companion, failure, hotkeys, spread, start_again};

const RESTART: Duration = Duration::from_secs(5);
/// Another one runs in this desktop session, started by i3 for example.
const RECHECK: Duration = Duration::from_secs(60);

pub fn command() -> Command {
    Command::new("daemon")
        .about("Run the background service in this terminal")
        .arg(
            Arg::new("port")
                .long("port")
                .value_parser(clap::value_parser!(u16).range(1024..))
                .help("UDP port, the same on every machine [default: 47800]"),
        )
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let port = matches.get_one("port").copied().unwrap_or(PORT);
    let config = Config {
        folder: murmur_cli::data_folder(),
        socket: murmur_client::default_path(),
        network: Network::tailnet(port),
        updater: Some(std::sync::Arc::new(spread::start)),
        starter: begin::starter(),
        terminal: std::env::current_exe().ok(),
        find_place: None,
        find_claude: Some(std::sync::Arc::new(murmur_agent::find_thoroughly)),
        find_tools: Some(std::sync::Arc::new(tools)),
        timing: timing(),
        version: murmur_daemon::VERSION.into(),
        news: crate::update::checker(),
        program: Some(crate::local::program(desktop)),
        speaker: Some(murmur_daemon::Speaker {
            check: std::sync::Arc::new(murmur_desktop::sound::check),
            play: std::sync::Arc::new(murmur_desktop::sound::play),
        }),
    };
    murmur_daemon::note_failures(&config.folder);
    let moving = tokio::spawn(crate::moving_on::keep(desktop));
    let desktop = tokio::spawn(keep_companion());
    let result = murmur_daemon::run(config, stopped()).await;
    desktop.abort();
    moving.abort();
    result.map(|()| exit::OK).map_err(|error| failure(&error))
}

/// What this machine has for agents and for the Human. The Human's shell is asked for
/// Claude Code only once, since that runs whatever is in its startup files.
fn tools() -> Tools {
    static ASKED: OnceLock<bool> = OnceLock::new();
    let is_there = || {
        murmur_agent::find_claude().is_some()
            || *ASKED.get_or_init(|| murmur_agent::find_thoroughly().is_some())
    };
    let claude = match murmur_agent::is_plugin_installed() {
        true => ClaudeThere::Ready,
        false if is_there() => ClaudeThere::NoPlugin,
        false => ClaudeThere::Missing,
    };
    let can_have = hotkeys::place() != Place::Nowhere;
    Tools {
        claude,
        keys: can_have.then(hotkeys::are_installed),
    }
}

async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Runs the desktop part beside the daemon where there is a desktop.
async fn keep_companion() {
    // What one from before the update knew, which i3 started. systemd may not know it.
    let mut taken = None;
    loop {
        if let Some(known) = companion::older::take_place().await {
            taken = Some(known);
        }
        let Some(desktop) = desktop().await.or_else(|| taken.clone()) else {
            // Nobody may have logged in yet, or it is a server.
            if !is_service() {
                return;
            }
            tokio::time::sleep(RECHECK).await;
            continue;
        };
        let Ok(mut process) = start_again("desktop") else {
            return;
        };
        let all = std::env::vars_os().filter_map(|(name, _)| name.into_string().ok());
        for name in of_claude(all.collect()) {
            process.env_remove(name);
        }
        process.envs(desktop);
        let ended = tokio::process::Command::from(process)
            .kill_on_drop(true)
            .status()
            .await;
        let busy = ended.is_ok_and(|status| status.code() == Some(companion::ALREADY.into()));
        tokio::time::sleep(if busy { RECHECK } else { RESTART }).await;
    }
}

/// The variables that tell of the Claude in which murmur was started. A window that the
/// desktop part opens would else be taken for a part of that Claude. Outside one, they are
/// settings of the Human, which stay.
fn of_claude(mut names: Vec<String>) -> Vec<String> {
    let is_inside = names.iter().any(|name| name == "CLAUDECODE");
    let own = ["CLAUDECODE", "CLAUDE_PID", "CLAUDE_PROJECT_DIR"];
    names.retain(|name| {
        is_inside && (own.contains(&name.as_str()) || name.starts_with("CLAUDE_CODE_"))
    });
    names
}

/// Whether systemd started this. It then may have done so before the desktop.
fn is_service() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("INVOCATION_ID").is_some()
}

/// What the desktop part needs to know about the desktop, beyond what this
/// process knows. `None` if there is none.
async fn desktop() -> Option<Vec<(String, String)>> {
    let is_display = |name: &str| matches!(name, "DISPLAY" | "WAYLAND_DISPLAY");
    let mut found = Vec::new();
    if is_service() {
        // Desktops tell systemd about themselves when somebody logs in.
        let mut ask = tokio::process::Command::new("systemctl");
        let ask = ask.args(["--user", "show-environment"]).output().await;
        let told = ask.map(|output| output.stdout).unwrap_or_default();
        found = shown(&String::from_utf8_lossy(&told));
    }
    let known = ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    let is_there = cfg!(any(target_os = "macos", windows))
        || known
        || found.iter().any(|(name, _)| is_display(name));
    is_there.then_some(found)
}

/// What a program has to know to use a desktop.
pub(crate) const WANTED: [&str; 6] = [
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_TYPE",
    "I3SOCK",
];

/// The part of systemd's environment that is about the desktop.
fn shown(environment: &str) -> Vec<(String, String)> {
    let lines = environment.lines().filter_map(|line| line.split_once('='));
    lines
        // Those with unusual characters are quoted for a shell. None of these is.
        .filter(|(name, value)| {
            WANTED.contains(name) && !value.is_empty() && !value.starts_with('$')
        })
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

/// Before there is any thread: a terminal of the page needs a program that takes it and
/// becomes the shell. Returns if this murmur was started for something else.
#[cfg(unix)]
pub fn become_shell(arguments: &[String]) {
    let [_, helper, shell] = arguments else {
        return;
    };
    if helper == murmur_daemon::TERMINAL_HELPER {
        let error = murmur_daemon::enter_terminal(shell.as_ref());
        eprintln!("murmur could not start {shell}: {error}");
        std::process::exit(exit::FAILED.into());
    }
}

/// The usual times. Only what is built for tests can have short ones, so that a new room gets
/// its lead at once.
fn timing() -> murmur_daemon::Timing {
    let usual = murmur_daemon::Timing::default();
    #[cfg(debug_assertions)]
    if std::env::var_os("MURMUR_TEST_TIMES").is_some() {
        let short = std::time::Duration::from_millis(200);
        return murmur_daemon::Timing {
            look: short,
            own_net: short,
            lead_settles: short,
            ..usual
        };
    }
    usual
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_desktop_part_does_not_look_like_a_part_of_a_claude() {
        let of = |names: &[&str]| {
            let names = names.iter().map(|name| (*name).to_owned());
            super::of_claude(names.collect())
        };
        let own = ["PATH", "CLAUDE_CONFIG_DIR", "CLAUDE_CODE_MAX_OUTPUT_TOKENS"];
        assert!(of(&own).is_empty());
        let inside = [&own[..], &["CLAUDECODE", "CLAUDE_CODE_SESSION_ID"]].concat();
        let gone = [
            "CLAUDE_CODE_MAX_OUTPUT_TOKENS",
            "CLAUDECODE",
            "CLAUDE_CODE_SESSION_ID",
        ];
        assert_eq!(of(&inside), gone);
    }

    #[test]
    fn the_desktop_is_found_in_what_systemd_knows() {
        let text = "HOME=/home/ann\nWAYLAND_DISPLAY=wayland-0\nDISPLAY=\n\
                    XDG_CURRENT_DESKTOP=ubuntu:GNOME\nXAUTHORITY=$'a\\nb'\nnonsense\n";
        let wayland = ("WAYLAND_DISPLAY".to_owned(), "wayland-0".to_owned());
        let name = ("XDG_CURRENT_DESKTOP".to_owned(), "ubuntu:GNOME".to_owned());
        assert_eq!(super::shown(text), [wayland, name]);
    }
}
