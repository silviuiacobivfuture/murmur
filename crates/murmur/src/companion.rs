//! `murmur desktop`: turns what the daemon reports into notifications. It is a
//! process of its own because a background service may have no display.

use std::{
    collections::HashSet,
    fs::{File, OpenOptions, TryLockError},
    path::PathBuf,
    sync::{Arc, mpsc},
    time::Duration,
};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_client::{Client, ClientError};
use murmur_desktop::{
    bar::Bar,
    notify::{Decision, Notifier, OpenWindow, Options},
};
use murmur_proto::{Activity, EntryId, Event, Failure, Item, Reply, Request, Status};

use crate::{Outcome, settings::Settings};

/// The exit code when another one is running.
pub const ALREADY: u8 = 5;
const RETRY: Duration = Duration::from_secs(1);
/// How long the daemon may take to answer a status bar.
const BAR_PATIENCE: Duration = Duration::from_secs(1);

/// Where notices wait that no channel could show.
pub fn notices() -> PathBuf {
    murmur_cli::data_folder().join("notices")
}

enum News {
    Activity(Box<Activity>),
    /// An agent answered the Human.
    Answer(Box<Item>),
    Status(Box<Status>),
}

pub async fn run(_: ArgMatches) -> Outcome {
    let Some(_lock) = lock()? else {
        return Ok(ALREADY);
    };
    let (news, incoming) = mpsc::channel();
    let runtime = tokio::runtime::Handle::current();
    // Notifying can block, so it has a thread of its own.
    std::thread::spawn(move || show(&incoming, &runtime));
    let program = std::env::current_exe().ok();
    loop {
        // The daemon may be starting, stopping or being updated.
        let _ = follow(&news).await;
        // An update puts another program in its place, an uninstall does not.
        let gone = |path: &PathBuf| matches!(path.try_exists(), Ok(false));
        if program.as_ref().is_some_and(gone) {
            return Ok(exit::OK);
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// The system releases the lock if this process crashes.
fn lock() -> Result<Option<File>, Failure> {
    let path = murmur_client::default_path().with_file_name("desktop.lock");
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
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(failed(error)),
    }
}

async fn follow(news: &mpsc::Sender<News>) -> Result<(), ClientError> {
    let socket = murmur_client::default_path();
    let mut stream = Client::connect(&socket).await?;
    let mut client = Client::connect(&socket).await?;
    stream.request(&Request::Subscribe).await?;
    let send = |item| news.send(item).map_err(|_| ClientError::Disconnected);
    // Approvals that arrived while nothing was listening still need an answer.
    let mut known = HashSet::new();
    let mut told = newest(&mut client)
        .await?
        .first()
        .map(|item| item.timestamp);
    let mut status = ask_status(&mut client).await?;
    loop {
        // First, since it says how to notify.
        send(News::Status(Box::new(status.clone())))?;
        for item in status.approvals.iter().chain(&status.questions) {
            if known.insert(item.id) {
                send(News::Activity(Box::new(Activity::ApprovalNeeded(
                    item.clone(),
                ))))?;
            }
        }
        status = loop {
            match stream.next().await? {
                Reply::Activity(Activity::StatusChanged) => break ask_status(&mut client).await?,
                Reply::Activity(Activity::HistoryChanged) => {
                    let items = newest(&mut client).await?;
                    let is_new = |item: &&Item| Some(item.timestamp) > told;
                    for item in items.iter().filter(is_new).rev() {
                        if matches!(item.event, Event::Answer(_)) {
                            send(News::Answer(Box::new(item.clone())))?;
                        }
                    }
                    told = told.max(items.first().map(|item| item.timestamp));
                }
                Reply::Activity(Activity::ApprovalNeeded(item)) => {
                    if known.insert(item.id) {
                        send(News::Activity(Box::new(Activity::ApprovalNeeded(item))))?;
                    }
                }
                Reply::Activity(activity) => send(News::Activity(Box::new(activity)))?,
                _ => return Err(ClientError::Malformed),
            }
        };
    }
}

/// The last entries of the history, newest first.
async fn newest(client: &mut Client) -> Result<Vec<Item>, ClientError> {
    let request = Request::History {
        before: None,
        limit: 20,
    };
    match client.request(&request).await {
        Ok(Reply::Items { items }) => Ok(items),
        // This machine is in no session yet.
        Err(ClientError::Refused(_)) => Ok(Vec::new()),
        Ok(_) => Err(ClientError::Malformed),
        Err(error) => Err(error),
    }
}

async fn ask_status(client: &mut Client) -> Result<Status, ClientError> {
    match client.request(&Request::Status).await? {
        Reply::Status(status) => Ok(status),
        _ => Err(ClientError::Malformed),
    }
}

fn show(incoming: &mpsc::Receiver<News>, runtime: &tokio::runtime::Handle) {
    let runtime = runtime.clone();
    let mut notifier = Notifier::new(options(), move |decision| {
        runtime.spawn(decide(decision));
    });
    let mut waiting: HashSet<EntryId> = HashSet::new();
    while let Ok(news) = incoming.recv() {
        match news {
            News::Status(status) => {
                notifier.set_status(&status);
                let open = status.approvals.iter().chain(&status.questions);
                let open: HashSet<_> = open.map(|item| item.id).collect();
                for answered in waiting.difference(&open) {
                    notifier.answered(answered);
                }
                waiting.retain(|id| open.contains(id));
            }
            News::Answer(item) => {
                let _ = notifier.answer(&item);
            }
            News::Activity(activity) => {
                if let Activity::ApprovalNeeded(item) = &*activity {
                    waiting.insert(item.id);
                }
                notifier.set_cursor(Settings::load().cursor);
                // It falls back by itself; what is left is for `murmur doctor`.
                let _ = notifier.notify(&activity);
            }
        }
    }
}

fn open_window() {
    let program = std::env::current_exe().unwrap_or_else(|_| "murmur".into());
    let opened = std::process::Command::new(program)
        .args(["ui", "--notify"])
        .spawn();
    if let Ok(mut window) = opened {
        // Waiting for it keeps no finished process behind.
        std::thread::spawn(move || window.wait());
    }
}

fn options() -> Options {
    Options {
        display: None,
        cursor: Settings::load().cursor,
        folder: notices(),
        window: Some(Arc::new(open_window) as OpenWindow),
    }
}

/// Carries out the answer given in a notification.
async fn decide(Decision { message, allow }: Decision) {
    let answer = async {
        let mut client = Client::connect(&murmur_client::default_path()).await?;
        let request = Request::Decide {
            message,
            allow,
            note: String::new(),
        };
        client.request(&request).await
    };
    if let Err(error) = answer.await {
        // With a PIN the notification cannot allow anything, and says so.
        tokio::task::spawn_blocking(move || show_problem(error.failure()));
    }
}

/// For errors of commands that no terminal shows.
pub fn show_problem(problem: Failure) {
    let mut notifier = Notifier::new(options(), |_| {});
    let _ = notifier.notify(&Activity::Problem(problem));
}

pub async fn bar(matches: ArgMatches) -> Outcome {
    let status = async {
        let mut client = Client::connect(&murmur_client::default_path()).await?;
        ask_status(&mut client).await
    };
    let status = tokio::time::timeout(BAR_PATIENCE, status).await;
    let status = status.ok().and_then(Result::ok);
    let bar = Bar::new(status.as_ref(), &notices());
    let json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    println!("{}", if json { bar.json() } else { bar.text() });
    Ok(exit::OK)
}
