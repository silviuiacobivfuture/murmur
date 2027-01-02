//! Shows the cards on Linux. While there are none, the thread sleeps, and there is neither
//! a window nor a connection to the display.

use std::{
    env,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use murmur_proto::ScreenPlace;

use super::{
    CardOptions, Command, OnPress,
    screen::{Screen, Stack},
    wayland::Wayland,
    x11::X11,
};
use crate::DesktopError;

/// How often the pointer is looked at while cards are there.
const FRAME: Duration = Duration::from_millis(40);
/// News about files come more often than anybody reads them.
const REDRAW: Duration = Duration::from_millis(100);
/// Times and speeds change without news.
const REFRESH: Duration = Duration::from_millis(250);
/// How often to look for fullscreen windows and a locked screen.
const RECHECK: Duration = Duration::from_millis(500);
/// A display that hangs must not hold up the caller, which then uses another channel.
const PATIENCE: Duration = Duration::from_millis(1_500);

/// What happens on the cards.
pub(super) enum Event {
    /// The pointer is on the cards of a place, or left them.
    Pointer(Option<ScreenPlace>),
    /// In points from their corner.
    Press(ScreenPlace, (f32, f32)),
}

/// A connection to a display.
pub(super) trait Surface: Send {
    fn scale(&self) -> f32;
    /// Puts exactly these on the screen.
    fn show(&mut self, stacks: &[Stack]) -> Result<(), DesktopError>;
    fn events(&mut self) -> Result<Vec<Event>, DesktopError>;
    /// Whether a window is fullscreen, or the screen is locked.
    fn is_away(&mut self) -> Result<bool, DesktopError>;
}

pub(super) fn open(display: Option<&str>) -> Result<Box<dyn Surface>, DesktopError> {
    if display.is_none() && env::var_os("WAYLAND_DISPLAY").is_some() {
        return Ok(Box::new(Wayland::open()?));
    }
    Ok(Box::new(X11::open(display)?))
}

struct Told {
    command: Command,
    reply: Option<SyncSender<bool>>,
}

pub(crate) struct Thread {
    told: Sender<Told>,
    is_away: Arc<AtomicBool>,
}

impl Thread {
    pub fn start(
        display: Option<&str>,
        options: &CardOptions,
        pressed: OnPress,
    ) -> Result<Self, DesktopError> {
        // Closed again at once: this only finds out whether it works.
        drop(open(display)?);
        let screen = Screen::new(options.font, options.settings);
        let screen = screen.ok_or_else(|| DesktopError::NoDisplay("there is no font".into()))?;
        let (told, inbox) = channel();
        let is_away = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            display: display.map(str::to_owned),
            screen,
            pressed,
            surface: None,
            is_away: is_away.clone(),
            checked: None,
            drawn: None,
            is_new: false,
        };
        thread::Builder::new()
            .name("cards".into())
            .spawn(move || worker.run(&inbox))
            .map_err(|error| DesktopError::NoDisplay(error.to_string()))?;
        Ok(Self { told, is_away })
    }

    pub fn tell(&mut self, command: Command) {
        let _ = self.told.send(Told {
            command,
            reply: None,
        });
    }

    pub fn ask(&mut self, command: Command) -> bool {
        let (reply, answer) = sync_channel(1);
        let told = Told {
            command,
            reply: Some(reply),
        };
        self.told.send(told).is_ok() && answer.recv_timeout(PATIENCE).unwrap_or(false)
    }

    pub fn is_away(&self) -> bool {
        self.is_away.load(Ordering::Relaxed)
    }
}

struct Worker {
    display: Option<String>,
    screen: Screen,
    pressed: OnPress,
    surface: Option<Box<dyn Surface>>,
    is_away: Arc<AtomicBool>,
    checked: Option<Instant>,
    drawn: Option<Instant>,
    /// Something is not on the screen yet.
    is_new: bool,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Told>) {
        loop {
            let told = if self.screen.is_busy(Instant::now()) {
                let is_away = self.is_away.load(Ordering::Relaxed);
                inbox.recv_timeout(if is_away { RECHECK } else { FRAME })
            } else {
                self.close();
                inbox.recv().map_err(RecvTimeoutError::from)
            };
            match told {
                Ok(Told { command, reply }) => self.take(command, reply),
                Err(RecvTimeoutError::Timeout) => {
                    let _ = self.frame(false);
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn close(&mut self) {
        self.surface = None;
        self.checked = None;
        self.drawn = None;
        self.is_away.store(false, Ordering::Relaxed);
    }

    fn take(&mut self, command: Command, reply: Option<SyncSender<bool>>) {
        let (is_taken, press) = self.screen.take(command, Instant::now());
        self.is_new = true;
        if let Some(press) = press {
            (self.pressed)(press);
        }
        let is_shown = self.frame(reply.is_some()).is_ok();
        if let Some(reply) = reply {
            let is_shown = is_taken && is_shown && !self.is_away.load(Ordering::Relaxed);
            if is_taken && !is_shown {
                // The caller tells it in another way.
                self.screen.take_back();
            }
            // The caller may have stopped waiting.
            let _ = reply.send(is_shown);
        }
    }

    /// Looks at the pointer and draws what is new. `now`: without waiting for more news.
    fn frame(&mut self, at_once: bool) -> Result<(), DesktopError> {
        let result = self.try_frame(at_once);
        if result.is_err() {
            // The next one begins with a new connection.
            self.surface = None;
            self.is_away.store(true, Ordering::Relaxed);
        }
        result
    }

    fn try_frame(&mut self, at_once: bool) -> Result<(), DesktopError> {
        let now = Instant::now();
        if !self.screen.is_busy(now) {
            return Ok(());
        }
        let is_over =
            |at: Option<Instant>, time| at.is_none_or(|at| now.duration_since(at) >= time);
        if is_over(self.checked, RECHECK) || at_once {
            self.checked = Some(now);
            let is_away = match &mut self.surface {
                Some(surface) => surface.is_away()?,
                none => {
                    let surface = none.insert(open(self.display.as_deref())?);
                    surface.is_away()?
                }
            };
            let was_away = self.is_away.swap(is_away, Ordering::Relaxed);
            self.is_new |= was_away != is_away;
            if is_away {
                self.surface = None;
            }
        }
        let Some(surface) = &mut self.surface else {
            return Ok(());
        };
        for event in surface.events()? {
            self.is_new = true;
            match event {
                Event::Pointer(place) => self.screen.pointer(place),
                Event::Press(place, at) => {
                    for press in self.screen.press(place, at, now) {
                        (self.pressed)(press);
                    }
                }
            }
        }
        let is_due = self.is_new && is_over(self.drawn, REDRAW);
        if at_once || is_due || is_over(self.drawn, REFRESH) {
            self.drawn = Some(now);
            self.is_new = false;
            surface.show(&self.screen.stacks(surface.scale(), now))?;
        }
        Ok(())
    }
}
