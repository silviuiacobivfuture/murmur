//! `murmur desktop`: turns what the daemon reports into notifications, and opens
//! windows for new agents. It is a process of its own because a background service
//! may have no display.

mod follow;
mod sensing;
mod show;
mod ssh_window;
pub(crate) mod terminal;
pub(crate) mod windows;

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::PathBuf,
    sync::{Arc, mpsc},
    time::Duration,
};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_client::Client;
use murmur_core::Popups;
use murmur_desktop::{
    bar::Bar,
    notify::{Notifier, OpenWindow, Options},
};
use murmur_proto::{Activity, Failure, Status};

use crate::{Outcome, hotkeys, settings::Settings};

/// The exit code when another one is running.
pub const ALREADY: u8 = 5;
const RETRY: Duration = Duration::from_secs(1);
/// How long the daemon may take to say how to notify.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long the daemon may take to answer a status bar.
const BAR_PATIENCE: Duration = Duration::from_secs(1);

/// Where notices wait that no channel could show.
pub fn notices() -> PathBuf {
    murmur_cli::data_folder().join("notices")
}

pub async fn run(_: ArgMatches) -> Outcome {
    let Some(_lock) = lock()? else {
        return Ok(ALREADY);
    };
    let (news, incoming) = mpsc::channel();
    let runtime = tokio::runtime::Handle::current();
    // Notifying can block, so it has a thread of its own.
    std::thread::spawn(move || show::show(&incoming, &runtime));
    let program = std::env::current_exe().ok();
    tokio::spawn(hotkeys::listener::keep());
    hotkeys::refresh::when_new();
    crate::clip::watch();
    tokio::spawn(terminal::keep());
    tokio::spawn(sensing::keep());
    tokio::spawn(windows::keep());
    loop {
        // The daemon may be starting, stopping or being updated.
        let _ = follow::all(&news).await;
        // An update puts another program in its place, an uninstall does not.
        let gone = |path: &PathBuf| matches!(path.try_exists(), Ok(false));
        if program.as_ref().is_some_and(gone) {
            return Ok(exit::OK);
        }
        tokio::time::sleep(RETRY).await;
    }
}

fn lock_file() -> PathBuf {
    // A socket on Windows is in no folder.
    let beside = if cfg!(windows) {
        crate::settings::path()
    } else {
        murmur_client::default_path()
    };
    beside.with_file_name("desktop.lock")
}

/// The system releases the lock if this process crashes.
fn lock() -> Result<Option<File>, Failure> {
    let path = lock_file();
    let failed = |error: std::io::Error| Failure {
        code: "desktop.lock".into(),
        message: format!("{} could not be used", path.display()),
        why: error.to_string(),
        fix: "check the folder's permissions and free space".into(),
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(failed)?;
    // `is_running` may hold it for a moment.
    for wait in [50, 50, 0] {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(wait)),
            Err(TryLockError::Error(error)) => return Err(failed(error)),
        }
    }
    Ok(None)
}

/// Whether the desktop part runs, in this desktop session or another one.
pub fn is_running() -> bool {
    let file = OpenOptions::new().write(true).open(lock_file());
    file.is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Starts another murmur command, as if a hotkey had done it.
pub(crate) fn again(arguments: &[&str]) {
    if arguments.first() == Some(&"ui") && windows::open(arguments, None) {
        return;
    }
    let program = std::env::current_exe().unwrap_or_else(|_| "murmur".into());
    let started = std::process::Command::new(program).args(arguments).spawn();
    if let Ok(mut process) = started {
        // Waiting for it keeps no finished process behind.
        std::thread::spawn(move || process.wait());
    }
}

fn options() -> Options {
    Options {
        display: None,
        cursor: Settings::load().cursor,
        folder: notices(),
        window: Some(Arc::new(|| again(&["ui", "--notify"])) as OpenWindow),
    }
}

/// For errors of commands that no terminal shows.
pub fn show_problem(problem: Failure) {
    let mut notifier = Notifier::new(options(), |_| {});
    let _ = notifier.notify(&Activity::Problem(problem));
}

/// Says that something was done. With notifications off, only errors are told.
pub async fn tell_if_wanted(title: &str, body: impl Fn(Option<&Status>) -> String) {
    let status = async {
        let mut client = Client::connect(&murmur_client::default_path()).await?;
        follow::ask_status(&mut client).await
    };
    let status = tokio::time::timeout(PATIENCE, status).await;
    let status = status.ok().and_then(Result::ok);
    let is_off = |status: &Status| status.popups == Popups::Off;
    if !status.as_ref().is_some_and(is_off) {
        tell(title, &body(status.as_ref()));
    }
}

/// For commands that no terminal shows.
fn tell(title: &str, body: &str) {
    let mut notifier = Notifier::new(options(), |_| {});
    let _ = notifier.tell(title, body);
}

pub async fn bar(matches: ArgMatches) -> Outcome {
    let status = async {
        let mut client = Client::connect(&murmur_client::default_path()).await?;
        follow::ask_status(&mut client).await
    };
    let status = tokio::time::timeout(BAR_PATIENCE, status).await;
    let status = status.ok().and_then(Result::ok);
    let bar = Bar::new(status.as_ref(), &notices());
    let json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    println!("{}", if json { bar.json() } else { bar.text() });
    Ok(exit::OK)
}
