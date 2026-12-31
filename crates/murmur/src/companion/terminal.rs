//! Opens a terminal window on this desktop for an agent that the Human starts from
//! anywhere. The daemon asks for it, since it may have no display.
//!
//! The command line of the terminal has the path of murmur, a word and a number.
//! Folder, name and key are never in it: other accounts can read it, and each
//! terminal has its own idea of quoting.

mod systems;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_daemon::StartError;
use murmur_proto::{Failure, Reply, Request, StartAsk, StartReply};

pub(crate) use self::systems::script;
use self::systems::{on_mac, on_windows};
use super::RETRY;
use crate::settings::Settings;

/// How soon a terminal that cannot open says so.
const TRIED: Duration = Duration::from_millis(700);
/// How often to look whether another terminal was chosen or installed.
const LOOK: Duration = Duration::from_secs(20);
pub const STARTED: &str = "started";

/// A terminal, and what it wants before the program to run.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Terminal {
    name: String,
    program: PathBuf,
    before: &'static [&'static str],
}

/// In the order in which they are tried if nothing says which one the Human uses.
const KNOWN: [&str; 14] = [
    "alacritty",
    "kitty",
    "foot",
    "wezterm",
    "ghostty",
    "ptyxis",
    "kgx",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "mate-terminal",
    "terminator",
    "urxvt",
    "xterm",
];

/// Most take the program after `-e`, as xterm did.
fn before(name: &str) -> &'static [&'static str] {
    match name {
        "kitty" | "foot" | "footclient" | "xdg-terminal-exec" => &[],
        "wezterm" => &["start", "--"],
        "gnome-terminal" | "ptyxis" => &["--"],
        // Without this, one that runs already opens it with its own variables.
        "xfce4-terminal" => &["--disable-server", "-x"],
        "mate-terminal" | "terminator" => &["-x"],
        _ => &["-e"],
    }
}

/// The terminals that the desktop brings.
fn of_desktop(desktop: &str) -> &'static [&'static str] {
    let desktop = desktop.to_ascii_lowercase();
    let is = |name: &str| desktop.split(':').any(|one| one == name);
    if is("gnome") {
        &["ptyxis", "kgx", "gnome-terminal"]
    } else if is("kde") {
        &["konsole"]
    } else if is("xfce") {
        &["xfce4-terminal"]
    } else if is("mate") {
        &["mate-terminal"]
    } else {
        &[]
    }
}

/// The Human's choice counts alone: another one would hide that it is wrong.
fn find(
    chosen: Option<&str>,
    variable: Option<&str>,
    desktop: &str,
    which: impl Fn(&str) -> Option<PathBuf>,
) -> Option<Terminal> {
    let terminal = |name: &str| {
        let program = which(name)?;
        // Debian's name for it leads to the real one.
        let real = program.canonicalize().unwrap_or_else(|_| program.clone());
        let real = real.file_name()?.to_string_lossy().into_owned();
        let name = Path::new(name).file_name()?.to_string_lossy().into_owned();
        Some(Terminal {
            before: before(if name == "x-terminal-emulator" {
                &real
            } else {
                &name
            }),
            name,
            program,
        })
    };
    if let Some(chosen) = chosen {
        return terminal(chosen);
    }
    let first = variable.into_iter().chain(["xdg-terminal-exec"]);
    let then = of_desktop(desktop).iter().copied();
    let mut all = first
        .chain(then)
        .chain(["x-terminal-emulator"])
        .chain(KNOWN);
    all.find_map(terminal)
}

fn which(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_owned());
    }
    if name.is_empty() || path.components().count() != 1 {
        return None;
    }
    let all = std::env::var_os("PATH").unwrap_or_default();
    let mut all = std::env::split_paths(&all).map(|folder| folder.join(name));
    all.find(|program| program.is_file())
}

/// What a new window would be, by name.
fn name() -> Option<String> {
    let chosen = Settings::load().terminal;
    if cfg!(target_os = "macos") {
        return Some(chosen.unwrap_or_else(|| "Terminal".into()));
    }
    if cfg!(windows) {
        let usual = which("wt.exe").map_or("console", |_| "Windows Terminal");
        return Some(chosen.unwrap_or_else(|| usual.into()));
    }
    here().map(|terminal| terminal.name)
}

fn here() -> Option<Terminal> {
    let text = |name| std::env::var(name).unwrap_or_default();
    let variable = text("TERMINAL");
    let chosen = Settings::load().terminal;
    find(
        chosen.as_deref(),
        Some(variable.as_str()).filter(|name| !name.is_empty()),
        &text("XDG_CURRENT_DESKTOP"),
        which,
    )
}

/// Whether there is a desktop where a window can open.
fn has_display() -> bool {
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    cfg!(any(windows, target_os = "macos")) || is_set("WAYLAND_DISPLAY") || is_set("DISPLAY")
}

/// Offers the daemon to open windows, as long as this program runs.
pub(super) async fn keep() {
    while has_display() {
        // The daemon may be starting, stopping or being updated.
        let _ = offer().await;
        tokio::time::sleep(RETRY).await;
    }
}

async fn offer() -> Result<(), ClientError> {
    let socket = murmur_client::default_path();
    let terminal = name();
    let mut client = Client::connect(&socket).await?;
    let offered = Request::Start(StartAsk::Desktop {
        terminal: terminal.clone(),
    });
    let mut reply = client.request(&offered).await?;
    loop {
        if let Reply::Start(StartReply::Open { id }) = reply {
            let opened = tokio::task::spawn_blocking(move || {
                let failure = open(&id).err().map(|error| Failure::from(&error));
                StartAsk::Opened {
                    id,
                    locked: is_locked(),
                    failure,
                }
            });
            if let Ok(opened) = opened.await {
                let mut other = Client::connect(&socket).await?;
                other.request(&Request::Start(opened)).await?;
            }
        }
        let next = client.next();
        tokio::pin!(next);
        reply = loop {
            tokio::select! {
                reply = &mut next => break reply?,
                () = tokio::time::sleep(LOOK) => {
                    if name() != terminal {
                        return Ok(());
                    }
                }
            }
        };
    }
}

/// Opens a window in which murmur runs the start `id`.
fn open(id: &str) -> Result<(), StartError> {
    let is_number = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric());
    if !is_number {
        return Err(StartError::Over);
    }
    run(id, &[STARTED, id])
}

/// Runs murmur with these words in a new window. `name` is for the file on a Mac.
pub(super) fn run(name: &str, words: &[&str]) -> Result<(), StartError> {
    let failed = |error: std::io::Error| StartError::Window(error.to_string());
    let murmur = std::env::current_exe().map_err(failed)?;
    if cfg!(target_os = "macos") {
        return on_mac(&murmur, name, words).map_err(failed);
    }
    if cfg!(windows) {
        return on_windows(&murmur, words).map_err(failed);
    }
    let terminal = here().ok_or(StartError::NoTerminal)?;
    let mut line: Vec<OsString> = vec![terminal.program.into()];
    line.extend(terminal.before.iter().map(OsString::from));
    line.push(murmur.into());
    line.extend(words.iter().map(OsString::from));
    // systemd ends everything a service started when it restarts the service.
    if std::env::var_os("INVOCATION_ID").is_some()
        && let Some(systemd_run) = which("systemd-run")
    {
        let mut scope: Vec<OsString> = vec![systemd_run.into()];
        scope.extend(["--user", "--scope", "--collect", "--quiet", "--"].map(OsString::from));
        scope.extend(line.iter().cloned());
        if start(&scope).is_ok() {
            return Ok(());
        }
    }
    start(&line).map_err(|why| StartError::Window(format!("{}: {why}", terminal.name)))
}

/// Starts it, and waits a moment in case it ends with an error.
fn start(line: &[OsString]) -> Result<(), String> {
    let [program, arguments @ ..] = line else {
        return Err("nothing to start".into());
    };
    let mut process = Command::new(program);
    process.args(arguments);
    quiet(&mut process);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut process, 0);
    let mut child = process.spawn().map_err(|error| error.to_string())?;
    std::thread::sleep(TRIED);
    match child.try_wait() {
        Ok(Some(status)) if !status.success() => Err(status.to_string()),
        _ => {
            // Waiting for it keeps no finished process behind.
            std::thread::spawn(move || child.wait());
            Ok(())
        }
    }
}

fn quiet(process: &mut Command) -> &mut Command {
    process
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
}

/// Whether the screen is locked, where that can be known. A lock program that does
/// not tell the system, such as i3lock, is not seen.
fn is_locked() -> bool {
    let said = |program: &str, arguments: &[&str]| {
        let mut asked = Command::new(program);
        let asked = asked.args(arguments).stdin(Stdio::null()).output();
        let said = asked.map(|output| output.stdout).unwrap_or_default();
        String::from_utf8_lossy(&said).trim().to_owned()
    };
    if cfg!(target_os = "macos") {
        let all = said("/usr/sbin/ioreg", &["-n", "Root", "-d1", "-a"]);
        let mut after = all.split("CGSSessionScreenIsLocked</key>").skip(1);
        return after.any(|rest| rest.trim_start().starts_with("<true/>"));
    }
    if cfg!(windows) {
        return false;
    }
    let session = std::env::var("XDG_SESSION_ID").ok();
    let session = session.unwrap_or_else(|| {
        let user = std::env::var("USER").unwrap_or_default();
        said(
            "loginctl",
            &["show-user", &user, "--property=Display", "--value"],
        )
    });
    let locked = ["show-session", &session, "--property=LockedHint", "--value"];
    !session.is_empty() && said("loginctl", &locked) == "yes"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(chosen: Option<&str>, variable: Option<&str>, desktop: &str, all: &[&str]) -> String {
        let which = |name: &str| {
            all.contains(&name)
                .then(|| PathBuf::from("/none").join(name))
        };
        let found = find(chosen, variable, desktop, which);
        found.map_or(String::new(), |one| {
            [&[one.name.as_str()], one.before].concat().join(" ")
        })
    }

    #[test]
    fn the_humans_choice_comes_first_and_a_wrong_one_is_not_hidden() {
        let all = ["kitty", "xterm", "konsole", "gnome-terminal"];
        assert_eq!(found(Some("xterm"), Some("kitty"), "KDE", &all), "xterm -e");
        assert_eq!(found(Some("gone"), Some("kitty"), "KDE", &all), "");
        assert_eq!(found(None, Some("kitty"), "KDE", &all), "kitty");
        assert_eq!(found(None, Some("gone"), "KDE", &all), "konsole -e");
        let ubuntu = found(None, None, "ubuntu:GNOME", &all);
        assert_eq!(ubuntu, "gnome-terminal --");
        assert_eq!(found(None, None, "i3", &all), "kitty");
        assert_eq!(
            found(None, None, "", &["xdg-terminal-exec", "foot"]),
            "xdg-terminal-exec"
        );
        assert_eq!(found(None, None, "", &[]), "");
    }

    #[test]
    fn only_a_number_reaches_a_command_line() {
        for id in ["", "a b", "-e", "a;b", "../x"] {
            assert!(matches!(open(id), Err(StartError::Over)), "{id:?}");
        }
    }
}
