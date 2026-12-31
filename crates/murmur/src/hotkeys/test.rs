//! `murmur hotkeys test`: shows which keys reach murmur, and does nothing else.
//!
//! Every desktop ends in the same place: it starts `murmur copy --notify` and
//! the like, itself or through `murmur keys`. While a test runs, a file says so.
//! Those commands then write a line into it instead of doing their work, so this
//! tests the whole way of a key, on every desktop.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use clap::{Arg, ArgMatches, Command};
use murmur_cli::{Env, Tone, exit};
use murmur_desktop::{
    DesktopError,
    hotkeys::{Action, Place},
};
use murmur_proto::Failure;

use super::{health::Health, rows, table};
use crate::{Outcome, companion, failure, settings::Settings};

const LOOK: Duration = Duration::from_millis(100);

pub(super) fn command() -> Command {
    Command::new("test")
        .about("Show which keys reach murmur. This copies and pastes nothing")
        .arg(
            Arg::new("seconds")
                .long("seconds")
                .value_name("NUMBER")
                .value_parser(clap::value_parser!(u64).range(1..=300))
                .default_value("30")
                .help("How long to wait for the keys"),
        )
}

fn file() -> PathBuf {
    murmur_cli::data_folder().join("hotkeys-test")
}

fn millis() -> u128 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_millis()
}

/// Whether these arguments are a hotkey's and a test took the press. The command
/// then must do nothing.
pub(crate) fn caught(arguments: &[String]) -> bool {
    let given = arguments.get(1..).unwrap_or_default().join(" ");
    let mut actions = Action::ALL.into_iter();
    actions.any(|action| action.arguments() == given) && record(&file(), &given)
}

fn record(file: &Path, press: &str) -> bool {
    let Ok(text) = fs::read_to_string(file) else {
        return false;
    };
    // If a test was killed, its file ends by itself.
    let ends = text.lines().next().and_then(|line| line.parse().ok());
    if ends.is_none_or(|ends: u128| ends < millis()) {
        return false;
    }
    let opened = OpenOptions::new().append(true).open(file);
    opened.is_ok_and(|mut file| writeln!(file, "{press}").is_ok())
}

/// The file, as long as the test runs.
struct Running {
    file: PathBuf,
    /// Its first line. Another test may have taken over.
    ends: String,
}

impl Running {
    fn start(file: PathBuf, patience: Duration) -> std::io::Result<Self> {
        let ends = (millis() + patience.as_millis()).to_string();
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&file, format!("{ends}\n"))?;
        Ok(Self { file, ends })
    }

    /// What was pressed since the start, in that order.
    fn presses(&self) -> Vec<Action> {
        let text = fs::read_to_string(&self.file).unwrap_or_default();
        let mut lines = text.lines();
        if lines.next() != Some(&self.ends) {
            return Vec::new();
        }
        let action = |line| Action::ALL.into_iter().find(|it| it.arguments() == line);
        lines.filter_map(action).collect()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let text = fs::read_to_string(&self.file).unwrap_or_default();
        if text.lines().next() == Some(&self.ends) {
            let _ = fs::remove_file(&self.file);
        }
    }
}

pub(super) async fn run(matches: &ArgMatches) -> Outcome {
    let seconds = matches.get_one("seconds").copied().unwrap_or(30);
    run_for(seconds, true).await
}

/// `at_terminal`: somebody can stop it with Ctrl+C.
pub(crate) async fn run_for(seconds: u64, at_terminal: bool) -> Outcome {
    let health = Health::look(Settings::read()?);
    let mut env = Env::real();
    let look = env.look();
    if health.place == Place::Nowhere {
        return Err(failure(&DesktopError::NoDisplay(
            "keys belong to a desktop, and this terminal has none".into(),
        )));
    }
    if !health.installed {
        let _ = env.print("The keys are not set up yet. Run `murmur hotkeys install`.");
        return Ok(exit::FAILED);
    }
    let keys = rows(&health.settings.hotkeys, health.place);
    let patience = Duration::from_secs(seconds);
    let running = Running::start(file(), patience).map_err(|error| not_started(&error))?;
    if at_terminal {
        let _ = env.print(&format!(
            "{}{}\nPress each of these keys now, one after the other. This copies and pastes nothing.\n\
             The test ends after {seconds} seconds, or when you press Ctrl+C.\n",
            look.heading("Test of the hotkeys"),
            table(&look, &keys)
        ));
    }

    let interrupted = tokio::signal::ctrl_c();
    tokio::pin!(interrupted);
    let begun = Instant::now();
    let mut told = 0;
    let mut arrived: Vec<Action> = Vec::new();
    let mut stopped = false;
    while begun.elapsed() < patience && !stopped && arrived.len() < keys.len() {
        tokio::select! {
            _ = &mut interrupted => stopped = true,
            () = tokio::time::sleep(LOOK) => {}
        }
        let presses = running.presses();
        for action in presses.iter().skip(told) {
            let row = Action::ALL.iter().position(|other| other == action);
            if let Some((keys, what)) = row.and_then(|row| keys.get(row)) {
                let done = look.paint(Tone::Good, "✓");
                let _ = env.print(&format!("{done} murmur received {keys}: {what}"));
            }
            if !arrived.contains(action) {
                arrived.push(*action);
            }
        }
        told = told.max(presses.len());
    }
    drop(running);
    let missing = Action::ALL.into_iter().zip(&keys);
    let missing: Vec<_> = missing
        .filter(|(action, _)| !arrived.contains(action))
        .map(|(_, (keys, _))| keys.as_str())
        .collect();
    let mut text = String::from("\n");
    if missing.is_empty() {
        text += "All keys reach murmur. If copy or paste still fails, run `murmur copy` and \
                 `murmur paste` in a terminal. They tell you why.";
        let _ = env.print(&text);
        return Ok(exit::OK);
    }
    text += &match arrived.is_empty() {
        true => "No key reached murmur.".to_owned(),
        false => format!("These keys did not reach murmur: {}.", missing.join(", ")),
    };
    text += "\nIf you pressed them, these are the likely causes:\n";
    for (index, cause) in causes(&health, daemon_runs().await, stopped)
        .iter()
        .enumerate()
    {
        text += &format!("{}. {cause}\n", index + 1);
    }
    let _ = env.print(&text);
    Ok(match arrived.is_empty() {
        true => exit::FAILED,
        false => exit::OK,
    })
}

async fn daemon_runs() -> bool {
    let socket = murmur_client::default_path();
    murmur_client::Client::connect(&socket).await.is_ok()
}

/// Each with its step. What murmur knows for certain comes first.
fn causes(health: &Health, daemon_runs: bool, stopped: bool) -> Vec<String> {
    let place = health.place.name();
    let mut certain = Vec::new();
    let mut possible = vec![
        "You pressed other keys. Each machine can have its own. Press the keys in the list above."
            .to_owned(),
    ];
    if let Some(refused) = &health.refused {
        certain.push(format!(
            "{}: {}. What to do: {}.",
            refused.message, refused.why, refused.fix
        ));
    }
    let listens = health.place.needs_listener();
    if listens && !daemon_runs {
        certain.push(
            "The background service does not run, and it waits for the keys here. Run `murmur \
             service start`."
                .into(),
        );
    } else if listens && !companion::is_running() {
        certain.push(
            "The part of murmur that works on the desktop does not run, and it waits for the \
             keys. Run `murmur service restart` in a terminal of the desktop."
                .into(),
        );
    }
    match (health.place, health.loaded) {
        (Place::I3, Some(false)) => {
            certain.push("i3 has not loaded the keys. Run `i3-msg reload`.".into());
        }
        (Place::I3, None) => {
            possible.push("i3 has possibly not loaded the keys. Run `i3-msg reload`.".into());
        }
        (Place::Gnome | Place::Cosmic, _) => possible.push(format!(
            "{place} has not loaded the keys. Log out of the desktop, and log in again."
        )),
        (Place::Portal, _) => possible.push(
            "Your desktop did not allow the keys. Look at the shortcuts in its settings, or run \
             `murmur hotkeys install` again."
                .into(),
        ),
        _ => {}
    }
    possible.push(
        "Another program takes the keys. Moonlight does this during a stream, and other keys help \
         then: `murmur hotkeys install --help`."
            .into(),
    );
    possible.push(
        "You are on another desktop or machine than this terminal, for example through SSH or a \
         stream. Press the keys on the desktop of this machine."
            .into(),
    );
    if stopped {
        possible.push(
            "The test ended because the terminal received Ctrl+C. If you pressed the keys for \
             copy, the terminal got them and murmur did not."
                .into(),
        );
    }
    certain.append(&mut possible);
    certain
}

fn not_started(error: &std::io::Error) -> Failure {
    failure(&DesktopError::File {
        path: file(),
        detail: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_running_test_takes_a_press() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("data/test");
        assert!(!record(&file, "paste --notify"));
        let running = Running::start(file.clone(), Duration::from_secs(60)).unwrap();
        assert!(record(&file, "paste --notify"));
        assert!(record(&file, "copy --notify"));
        let presses = running.presses();
        assert_eq!(presses, [Action::History, Action::SendClipboard]);
        drop(running);
        assert!(!file.exists());

        // Killed before it could take the file away.
        fs::write(&file, "1000\n").unwrap();
        assert!(!record(&file, "paste --notify"));
    }

    #[test]
    fn a_new_test_takes_over_and_keeps_its_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("test");
        let first = Running::start(file.clone(), Duration::from_secs(60)).unwrap();
        let second = Running::start(file.clone(), Duration::from_secs(90)).unwrap();
        assert!(record(&file, "paste --notify"));
        assert!(first.presses().is_empty());
        drop(first);
        assert_eq!(second.presses(), [Action::History]);
    }

    #[test]
    fn what_is_certain_is_the_first_cause() {
        let health = |place, loaded| Health {
            place,
            installed: true,
            loaded,
            refused: None,
            missing: Vec::new(),
            settings: Settings::default(),
        };
        let i3 = causes(&health(Place::I3, Some(false)), true, false);
        assert!(i3[0].contains("i3-msg reload"), "{i3:?}");
        // Loaded for certain, so that is no cause.
        let i3 = causes(&health(Place::I3, Some(true)), true, false).join("\n");
        assert!(!i3.contains("reload") && i3.contains("Moonlight"), "{i3}");
        let system = causes(&health(Place::System, None), false, false);
        assert!(system[0].contains("murmur service start"), "{system:?}");
        for place in [Place::Gnome, Place::Cosmic] {
            let all = causes(&health(place, None), false, true).join("\n");
            assert!(all.contains("Log out") && all.contains("Ctrl+C"), "{all}");
        }
    }

    #[test]
    fn only_the_exact_commands_of_the_keys_count() {
        let given = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        // Whatever test runs on this machine, these are typed by a person.
        assert!(!caught(&given("murmur copy")));
        assert!(!caught(&given("murmur paste --continue --notify")));
        assert!(!caught(&given("murmur")));
    }
}
