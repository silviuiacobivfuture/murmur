//! `murmur watch`: a live screen on a terminal, lines or JSON anywhere else.

use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use crossterm::{
    cursor,
    event::{Event as Input, KeyCode, KeyEventKind, KeyModifiers, poll, read},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen},
};
use murmur_client::Client;
use murmur_proto::{Activity, Item, Reply, Request, Status};
use tokio::{
    sync::mpsc,
    time::{Instant, interval, sleep},
};

use super::{
    NO_SESSION, Outcome,
    messages::{Names, is_visible, preview, summary},
    status,
    watch_log::{Seen, activity},
};
use crate::{
    CliError, Env,
    ask::RawMode,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone, delivery_state},
    text::{clean, fit},
};

const RECENT: u16 = 30;
const RETRY: Duration = Duration::from_secs(1);
/// Transfers can report many times per second.
const FRAME: Duration = Duration::from_millis(100);
const BUFFER: usize = 256;

type News = Result<Activity, CliError>;

pub async fn run(env: &mut Env) -> Outcome {
    // Fail at once when nothing is running, rather than showing an empty view.
    let mut daemon = Daemon::connect(env).await?;
    let live = env.width.is_some() && env.can_ask();
    if env.json || !live {
        return lines(env, &mut daemon).await;
    }
    let screen = Screen::enter().map_err(|error| CliError::Output(error.to_string()))?;
    let result = show(env, &mut daemon).await;
    drop(screen);
    result
}

/// Sends what happens to a channel. Reading runs in its own task because it
/// must not be cancelled in the middle of a line.
async fn subscribe(env: &Env) -> Result<mpsc::Receiver<News>, CliError> {
    let mut client = Client::connect(&env.socket).await?;
    if let Some(session) = env.session.clone() {
        client.request(&Request::Select { session }).await?;
    }
    let (sender, receiver) = mpsc::channel(BUFFER);
    tokio::spawn(async move {
        let mut reply = client.request(&Request::Subscribe).await;
        loop {
            let news = match reply {
                Ok(Reply::Activity(activity)) => Ok(activity),
                // A daemon may confirm the subscription first.
                Ok(_) => Ok(Activity::StatusChanged),
                Err(error) => Err(CliError::Client(error)),
            };
            let ended = news.is_err();
            if sender.send(news).await.is_err() || ended {
                return;
            }
            reply = client.next().await;
        }
    });
    Ok(receiver)
}

async fn lines(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let mut news = subscribe(env).await?;
    let mut seen = Seen::default();
    if !env.json {
        seen.status(&env.look(), &daemon.status().await?);
        let items = daemon.history(None, RECENT).await?;
        let names = Names::new(&daemon.status().await?, &items);
        seen.history(&env.look(), &names, &items);
        env.note("Following the session. Press Ctrl+C to stop.");
    }
    while let Some(event) = news.recv().await {
        let event = event?;
        if env.json {
            // One object per line, whatever the output is.
            let line = crate::json::render(&Reply::Activity(event), false)?;
            env.print(&line)?;
            continue;
        }
        let look = env.look();
        let new = match &event {
            Activity::StatusChanged => seen.status(&look, &daemon.status().await?),
            Activity::HistoryChanged => {
                let items = daemon.history(None, RECENT).await?;
                let names = Names::new(&daemon.status().await?, &items);
                seen.history(&look, &names, &items)
            }
            other => activity(&look, other).into_iter().collect(),
        };
        for line in new {
            env.print(&line)?;
        }
    }
    Ok(exit::OK)
}

/// The alternate screen. The normal one returns on every way out.
struct Screen {
    _raw: RawMode,
}

impl Screen {
    fn enter() -> io::Result<Self> {
        let screen = Self {
            _raw: RawMode::enter()?,
        };
        execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), cursor::Show, LeaveAlternateScreen);
    }
}

enum Key {
    Quit,
    Interrupt,
    Redraw,
}

fn keys(stopped: Arc<AtomicBool>) -> mpsc::Receiver<Key> {
    let (sender, receiver) = mpsc::channel(8);
    thread::spawn(move || {
        while !stopped.load(Ordering::Relaxed) {
            // Wakes up regularly to notice that the view was closed.
            match poll(Duration::from_millis(200)) {
                Ok(false) => continue,
                Ok(true) => {}
                Err(_) => return,
            }
            let key = match read() {
                Ok(Input::Key(key)) if key.kind == KeyEventKind::Release => continue,
                Ok(Input::Key(key)) => match key.code {
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        Key::Interrupt
                    }
                    KeyCode::Char('q') | KeyCode::Esc => Key::Quit,
                    _ => continue,
                },
                Ok(Input::Resize(..)) => Key::Redraw,
                Ok(_) => continue,
                Err(_) => return,
            };
            if sender.blocking_send(key).is_err() {
                return;
            }
        }
    });
    receiver
}

/// Resolves when the system asks the program to end.
async fn terminated() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut end), Ok(mut hangup)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        ) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = end.recv() => {}
            _ = hangup.recv() => {}
        }
    }
    #[cfg(not(unix))]
    std::future::pending::<()>().await;
}

#[derive(Default)]
struct Model {
    status: Option<Status>,
    items: Vec<Item>,
    problem: Option<String>,
}

impl Model {
    async fn load(&mut self, daemon: &mut Daemon) -> Result<(), CliError> {
        self.status = Some(daemon.status().await?);
        self.items = daemon.history(None, RECENT).await?;
        self.problem = None;
        Ok(())
    }
}

async fn show(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let stopped = Arc::new(AtomicBool::new(false));
    let mut keys = keys(Arc::clone(&stopped));
    let _stop = StopOnDrop(stopped);
    let mut news = subscribe(env).await?;
    let mut model = Model::default();
    model.load(daemon).await?;
    let mut tick = interval(Duration::from_secs(1));
    let mut end = std::pin::pin!(terminated());
    let mut last = Instant::now();
    loop {
        draw(env, &model)?;
        // A burst of news becomes one update.
        sleep(FRAME.saturating_sub(last.elapsed())).await;
        last = Instant::now();
        let event = tokio::select! {
            key = keys.recv() => match key {
                Some(Key::Interrupt) => return Ok(exit::INTERRUPTED),
                Some(Key::Redraw) => continue,
                Some(Key::Quit) | None => return Ok(exit::OK),
            },
            () = &mut end => return Ok(exit::INTERRUPTED),
            _ = tick.tick() => continue,
            event = news.recv() => event,
        };
        let mut result = match event {
            Some(Ok(Activity::Problem(failure))) => {
                model.problem = Some(format!(
                    "error[{}]: {}; fix: {}",
                    clean(&failure.code),
                    clean(&failure.message),
                    clean(&failure.fix)
                ));
                continue;
            }
            Some(Ok(_)) => Ok(()),
            Some(Err(error)) => Err(error),
            None => Err(CliError::Client(murmur_client::ClientError::Disconnected)),
        };
        while let Ok(more) = news.try_recv() {
            result = result.and(more.map(|_| ()));
        }
        if result.is_ok() {
            result = model.load(daemon).await;
        }
        let Err(error) = result else { continue };
        let failure = error.failure();
        model.problem = Some(format!(
            "{}; trying again. Fix: {}",
            failure.message, failure.fix
        ));
        // Keep the last known state on screen until the daemon is back.
        sleep(RETRY).await;
        if let Ok(new) = Daemon::connect(env).await {
            *daemon = new;
            if let Ok(new) = subscribe(env).await {
                news = new;
                let _ = model.load(daemon).await;
            }
        }
    }
}

struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn draw(env: &mut Env, model: &Model) -> Result<(), CliError> {
    let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
    env.width = Some(width.into());
    let look = env.look();
    let mut frame = String::from("\x1b[H");
    let lines = compose(&look, model, height.into());
    for (index, line) in lines.iter().enumerate() {
        // Clearing after each line, not the whole screen, avoids flicker.
        frame += &format!("{line}\x1b[K");
        if index + 1 < lines.len() {
            frame += "\r\n";
        }
    }
    frame += "\x1b[J";
    let mut out = io::stdout().lock();
    out.write_all(frame.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|error| CliError::Output(error.to_string()))
}

/// At most `height` lines: the status, as many recent entries as fit, and help.
fn compose(look: &Look, model: &Model, height: usize) -> Vec<String> {
    let width = look.width.unwrap_or(80);
    let mut lines: Vec<String> = match &model.status {
        Some(status) if status.session.is_some() => status::view(look, status)
            .lines()
            .map(str::to_owned)
            .collect(),
        _ => NO_SESSION
            .split_inclusive(". ")
            .map(str::to_owned)
            .collect(),
    };
    let footer = match &model.problem {
        Some(problem) => look.paint(Tone::Bad, &fit(&format!("✗ {problem}"), width)),
        None => look.paint(Tone::Quiet, &fit("live   q: quit", width)),
    };
    let room = height.saturating_sub(2);
    if lines.len() > room {
        lines.truncate(room.saturating_sub(1));
        let more = "… more in `murmur status`; enlarge the window to see it here";
        lines.push(look.paint(Tone::Quiet, &fit(more, width)));
    } else if let Some(status) = &model.status {
        let names = Names::new(status, &model.items);
        let free = (room - lines.len()).saturating_sub(2);
        let recent: Vec<_> = model
            .items
            .iter()
            .filter(|item| is_visible(item))
            .take(free)
            .collect();
        if !recent.is_empty() {
            lines.push(String::new());
            lines.push(look.paint(Tone::Quiet, "RECENT"));
            lines.extend(recent.into_iter().rev().map(|item| {
                let state = item.state.map_or(String::new(), |state| {
                    format!(" [{}]", delivery_state(state).1)
                });
                let text = format!(
                    "{}  {}{state}  {}",
                    look.time(item.timestamp.millis),
                    summary(&names, item),
                    preview(&item.event)
                );
                fit(text.trim_end(), width)
            }));
        }
    }
    lines.push(String::new());
    lines.push(footer);
    // Even a very low terminal keeps the footer in view.
    lines.split_off(lines.len().saturating_sub(height.max(1)))
}
