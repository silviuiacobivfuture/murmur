//! `murmur desktop`: turns what the daemon reports into notifications, and opens
//! windows for new agents. It is a process of its own because a background service
//! may have no display.

mod follow;
mod heard;
pub(crate) mod older;
mod sensing;
pub(crate) mod show;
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
use murmur_desktop::{
    bar::Bar,
    notify::{OpenWindow, Options},
    overlay::CardOptions,
};
use murmur_proto::Failure;

pub(crate) use heard::{Heard, cannot_show};
pub use heard::{offer_files, show_problem, tell_if_wanted};

use crate::{Outcome, hotkeys, moving_on, settings::Settings, update::running_version};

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
    let Some(held) = lock()? else {
        return Ok(ALREADY);
    };
    older::note(&held);
    let (news, incoming) = mpsc::channel();
    let runtime = tokio::runtime::Handle::current();
    // Notifying can block, so it has a thread of its own.
    std::thread::spawn(move || show::show(&incoming, &runtime));
    let program = older::Program::current();
    let keys = tokio::spawn(hotkeys::listener::keep());
    moving_on::when_new();
    crate::clip::watch();
    tokio::spawn(terminal::keep());
    tokio::spawn(sensing::keep());
    tokio::spawn(windows::keep(news.clone()));
    loop {
        // The daemon may be starting, stopping or being updated.
        let version = running_version().await;
        let is_other = version.as_deref().is_some_and(|it| it != older::VERSION);
        if let Some(program) = program.as_ref().filter(|it| is_other && it.is_replaced()) {
            // They must be free for the new one.
            keys.abort();
            program.become_it();
            return Ok(exit::OK);
        }
        if version.is_some() {
            let _ = follow::all(&news).await;
            let _ = news.send((String::new(), follow::News::Lost));
        }
        if program.as_ref().is_some_and(older::Program::is_gone) {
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
    let mut process = std::process::Command::new(program);
    // `murmur keys` waits at its own input. On Windows, a program that gets this input too does
    // not even start: the system makes it wait until the other one has read something.
    process.args(arguments).stdin(std::process::Stdio::null());
    let started = process.spawn();
    if let Ok(mut process) = started {
        // Waiting for it keeps no finished process behind.
        std::thread::spawn(move || process.wait());
    }
}

/// `cards` only for a program that stays, since they go with it.
fn options(cards: Option<CardOptions>) -> Options {
    Options {
        display: None,
        cursor: Settings::load().cursor,
        folder: notices(),
        window: Some(Arc::new(|| again(&["ui", "--notify"])) as OpenWindow),
        cards,
    }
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
