//! A small badge beside the pointer that shows what is moving between
//! machines. It never takes focus, and clicks pass through it.
//!
//! While nothing is shown there is no window and no connection to the display,
//! and its thread sleeps.

mod draw;
mod glyphs;
pub(crate) mod layout;
mod state;
pub(crate) mod window;

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel},
    thread,
    time::{Duration, Instant},
};

use crate::{DesktopError, x11::XError};
pub use state::BadgeEvent;
use state::{State, View};
use window::{Display, Window};

const FRAME: Duration = Duration::from_millis(16);
/// How often a visible badge checks for fullscreen windows, and how long a
/// failure to show it is remembered.
const RECHECK: Duration = Duration::from_millis(500);
/// Showing takes a few milliseconds. A display that hangs must not hold up the
/// caller, which then uses another channel.
const PATIENCE: Duration = Duration::from_millis(750);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadgeError {
    /// A window is fullscreen, so the badge stays away for now.
    Fullscreen,
    Unavailable(DesktopError),
}

impl From<XError> for BadgeError {
    fn from(error: XError) -> Self {
        Self::Unavailable(DesktopError::NoDisplay(error.0))
    }
}

impl From<DesktopError> for BadgeError {
    fn from(error: DesktopError) -> Self {
        Self::Unavailable(error)
    }
}

enum Command {
    Show(BadgeEvent, SyncSender<Result<(), BadgeError>>),
    Hide,
}

/// The badge. Dropping it removes it from the screen.
pub struct Badge {
    commands: Sender<Command>,
    display: Option<String>,
}

impl Badge {
    /// Starts the badge's thread. The display is only opened when needed.
    pub fn new(display: Option<&str>) -> Result<Self, DesktopError> {
        let (commands, inbox) = channel();
        let display = display.map(str::to_owned);
        let worker = Worker {
            display: display.clone(),
            state: State::default(),
            shown: None,
            failure: None,
        };
        thread::Builder::new()
            .name("badge".into())
            .spawn(move || worker.run(&inbox))
            .map_err(|error| DesktopError::NoDisplay(error.to_string()))?;
        Ok(Self { commands, display })
    }

    /// Shows an event, together with others that are still going on.
    pub fn show(&self, event: BadgeEvent) -> Result<(), BadgeError> {
        let stopped = || DesktopError::NoDisplay("the badge stopped working".into());
        let (reply, answer) = sync_channel(1);
        self.commands
            .send(Command::Show(event, reply))
            .map_err(|_| stopped())?;
        match answer.recv_timeout(PATIENCE) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                Err(DesktopError::NoDisplay("the X server does not answer".into()).into())
            }
            Err(RecvTimeoutError::Disconnected) => Err(stopped().into()),
        }
    }

    pub fn hide(&self) {
        let _ = self.commands.send(Command::Hide);
    }

    /// Whether an event could be shown now, without showing anything.
    pub fn check(&self) -> Result<(), BadgeError> {
        check(&Display::open(self.display.as_deref())?)
    }
}

fn check(display: &Display) -> Result<(), BadgeError> {
    if display.has_fullscreen()? {
        return Err(BadgeError::Fullscreen);
    }
    Ok(())
}

struct Shown {
    window: Window,
    view: View,
    checked: Instant,
}

struct Worker {
    display: Option<String>,
    state: State,
    shown: Option<Shown>,
    failure: Option<(Instant, BadgeError)>,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Command>) {
        loop {
            let command = if self.shown.is_some() {
                match inbox.recv_timeout(FRAME) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match inbox.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                }
            };
            match command {
                Some(Command::Show(event, reply)) => {
                    self.state.apply(&event, Instant::now());
                    let result = match self.shown {
                        Some(_) => Ok(()),
                        None => self.open(),
                    };
                    // The caller may have stopped waiting.
                    let _ = reply.send(result);
                }
                Some(Command::Hide) => self.close(),
                None => {
                    if self.refresh().is_err() {
                        self.close();
                    }
                }
            }
        }
    }

    fn close(&mut self) {
        self.shown = None;
        self.state.clear();
    }

    fn open(&mut self) -> Result<(), BadgeError> {
        let now = Instant::now();
        if let Some((at, error)) = &self.failure
            && now.duration_since(*at) < RECHECK
        {
            self.state.clear();
            return Err(error.clone());
        }
        self.failure = None;
        let result = self.try_open(now);
        if let Err(error) = &result {
            self.close();
            self.failure = Some((now, error.clone()));
        }
        result
    }

    fn try_open(&mut self, now: Instant) -> Result<(), BadgeError> {
        let display = Display::open(self.display.as_deref())?;
        check(&display)?;
        let Some(view) = self.state.view(now) else {
            return Ok(());
        };
        let picture = draw(&view, display.scale)?;
        let window = display.show(&picture)?;
        self.shown = Some(Shown {
            window,
            view,
            checked: now,
        });
        Ok(())
    }

    /// One frame. An error means that the badge has to go.
    fn refresh(&mut self) -> Result<(), BadgeError> {
        let now = Instant::now();
        let Some(shown) = &mut self.shown else {
            return Ok(());
        };
        let Some(view) = self.state.view(now) else {
            self.shown = None;
            return Ok(());
        };
        if now.duration_since(shown.checked) >= RECHECK {
            shown.checked = now;
            check(&shown.window.display)?;
            shown.window.raise()?;
        }
        if view != shown.view {
            let picture = draw(&view, shown.window.display.scale)?;
            shown.window.draw(&picture)?;
            shown.view = view;
        }
        Ok(shown.window.follow()?)
    }
}

fn draw(view: &View, scale: f32) -> Result<tiny_skia::Pixmap, XError> {
    draw::draw(view, &layout::layout(view), scale)
        .ok_or_else(|| XError("there is no memory for the badge".into()))
}

#[cfg(test)]
mod preview;
