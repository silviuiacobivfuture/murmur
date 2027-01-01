//! The live status on the whole screen: move, look closer, and answer what
//! waits. `murmur status --live` and `murmur watch`.

mod answer;
mod detail;
mod page;
mod terminal;
#[cfg(test)]
mod tests;

use std::time::Duration;

use murmur_proto::{Activity, Failure, Item, Status};
use tokio::{
    sync::mpsc,
    time::{Instant, interval, sleep},
};

pub use self::{answer::dialog, detail::choices};
use self::{
    page::{Open, View},
    terminal::{Keys, Press, Window},
};
use super::{
    Outcome,
    overview::{self, Target, Waits},
    requests::Can,
    watch::{News, RECENT, subscribe},
};
use crate::{CliError, Env, daemon::Daemon, error::exit, interrupt::Interrupt, text::clean};

const RETRY: Duration = Duration::from_secs(1);
/// Transfers can report many times per second.
const FRAME: Duration = Duration::from_millis(50);

/// What is known, and what the last action led to.
#[derive(Default)]
struct Model {
    status: Status,
    items: Vec<Item>,
    problem: Option<String>,
    done: Option<String>,
}

impl Model {
    async fn load(&mut self, daemon: &mut Daemon) -> Result<(), CliError> {
        self.status = daemon.status().await?;
        self.items = daemon.history(None, RECENT).await?;
        self.problem = None;
        Ok(())
    }

    /// What waits for the Human under this place.
    fn waits(&self, at: &Target) -> Option<Waits<'_>> {
        let all = Waits::all(&self.status);
        all.into_iter().find(|waits| waits.target() == *at)
    }
}

fn told(failure: &Failure) -> String {
    format!("{}. Fix: {}", clean(&failure.message), clean(&failure.fix))
}

/// What a key leads to.
enum Next {
    Stay,
    Leave(u8),
    Answer { at: Target, allow: bool },
}

pub async fn run(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let failed = |error: std::io::Error| CliError::Output(error.to_string());
    let end = Interrupt::watch().map_err(failed)?;
    let mut news = subscribe(env).await?;
    let mut model = Model::default();
    model.load(daemon).await?;
    let mut window = Window::enter().map_err(failed)?;
    let mut keys = Keys::read();
    let mut view = View::default();
    let mut tick = interval(Duration::from_secs(1));
    let mut last = Instant::now();
    loop {
        let (columns, height) = window.size();
        env.width = Some(columns);
        view.settle(&model);
        let lines = view.draw(&env.look(), &model, height);
        window.draw(&lines).map_err(failed)?;
        // A burst of news becomes one update.
        let event = tokio::select! {
            biased;
            () = end.received() => return Ok(exit::INTERRUPTED),
            key = keys.next() => {
                let Some(key) = key else { return Ok(exit::OK) };
                match view.press(key, &mut model) {
                    Next::Stay => {}
                    Next::Leave(code) => return Ok(code),
                    Next::Answer { at, allow } => {
                        // Questions read the keys themselves.
                        drop(keys);
                        window.pause().map_err(failed)?;
                        model.done = answer::ask(env, daemon, &model, &at, allow).await;
                        window.resume().map_err(failed)?;
                        keys = Keys::read();
                        view.open = None;
                        reload(env, daemon, &mut news, &mut model).await;
                    }
                }
                continue;
            }
            event = news.recv() => event,
            _ = tick.tick() => continue,
        };
        sleep(FRAME.saturating_sub(last.elapsed())).await;
        last = Instant::now();
        let mut result = match event {
            Some(Ok(Activity::Problem(failure))) => {
                model.problem = Some(told(&failure));
                continue;
            }
            Some(Ok(_)) => Ok(()),
            Some(Err(error)) => Err(error),
            None => Err(CliError::Client(murmur_client::ClientError::Disconnected)),
        };
        while let Ok(more) = news.try_recv() {
            result = result.and(more.map(|_| ()));
        }
        match result {
            Ok(()) => reload(env, daemon, &mut news, &mut model).await,
            Err(error) => reconnect(env, daemon, &mut news, &mut model, &error).await,
        }
    }
}

async fn reload(
    env: &Env,
    daemon: &mut Daemon,
    news: &mut mpsc::Receiver<News>,
    model: &mut Model,
) {
    if let Err(error) = model.load(daemon).await {
        reconnect(env, daemon, news, model, &error).await;
    }
}

/// Keeps the last known state on the screen until the daemon is back.
async fn reconnect(
    env: &Env,
    daemon: &mut Daemon,
    news: &mut mpsc::Receiver<News>,
    model: &mut Model,
    error: &CliError,
) {
    model.problem = Some(format!("{}. Trying again", told(&error.failure())));
    sleep(RETRY).await;
    if let Ok(new) = Daemon::connect(env).await {
        *daemon = new;
        if let Ok(new) = subscribe(env).await {
            *news = new;
            // What happened meanwhile. If it fails again, the next news say so.
            let _ = model.load(daemon).await;
        }
    }
}

impl View {
    fn press(&mut self, key: Press, model: &mut Model) -> Next {
        if key != Press::Redraw {
            model.done = None;
        }
        let Some(open) = &mut self.open else {
            return self.press_in_list(key, model);
        };
        let page = open.shown.max(2) - 1;
        match key {
            Press::Interrupt => return Next::Leave(exit::INTERRUPTED),
            Press::Up => open.top = open.top.saturating_sub(1),
            Press::Down => open.top += 1,
            Press::PageUp => open.top = open.top.saturating_sub(page),
            Press::PageDown | Press::Char(' ') => open.top += page,
            Press::Home => open.top = 0,
            Press::End => open.top = usize::MAX / 2,
            Press::Back | Press::Char('q') => self.open = None,
            Press::Enter | Press::Char('a' | 'd' | 'r') => {
                return Self::decide(open, key, model);
            }
            _ => {}
        }
        Next::Stay
    }

    fn press_in_list(&mut self, key: Press, model: &Model) -> Next {
        match key {
            Press::Interrupt => return Next::Leave(exit::INTERRUPTED),
            Press::Back | Press::Char('q') => return Next::Leave(exit::OK),
            Press::Up | Press::Char('k') => self.step(model, -1),
            Press::Down | Press::Char('j') => self.step(model, 1),
            Press::PageUp => self.step(model, -8),
            Press::PageDown | Press::Char(' ') => self.step(model, 8),
            Press::Home => self.step(model, isize::MIN),
            Press::End => self.step(model, isize::MAX),
            Press::Enter | Press::Right => {
                self.open = self.at.clone().map(Open::new);
            }
            _ => {}
        }
        Next::Stay
    }

    /// Nothing is answered whose end was not on the screen.
    fn decide(open: &Open, key: Press, model: &mut Model) -> Next {
        let Some(waits) = model.waits(&open.at) else {
            return Next::Stay;
        };
        let allow = match (waits.is_yes_or_no(), key) {
            (_, Press::Char('a' | 'd')) if cannot_be(key, waits) => {
                model.done = Some("That cannot be done here. The text above says why.".into());
                return Next::Stay;
            }
            (true, Press::Char('a')) | (false, Press::Enter | Press::Char('r')) => true,
            (true, Press::Char('d')) => false,
            _ => return Next::Stay,
        };
        if allow && !open.is_read {
            model.done = Some("There is more to read. Go to its end first, with Space.".into());
            return Next::Stay;
        }
        Next::Answer {
            at: open.at.clone(),
            allow,
        }
    }
}

/// Whether this answer to a request to move a role would not count here.
fn cannot_be(key: Press, waits: Waits) -> bool {
    let Waits::Role(request) = waits else {
        return false;
    };
    match Can::of(request) {
        Can::Answer => false,
        Can::Withdraw => key == Press::Char('a'),
        Can::Wait => true,
    }
}

/// The places that can be chosen, from top to bottom.
fn places(rows: &[overview::Row]) -> Vec<&Target> {
    rows.iter().filter_map(|row| row.at.as_ref()).collect()
}
