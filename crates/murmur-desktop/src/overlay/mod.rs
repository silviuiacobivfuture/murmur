//! Cards that murmur puts on the screen itself: its own notification boxes, and the files
//! on their way. They never take the keyboard, and they are gone with the program.
//!
//! What they say and when they go is the same everywhere (`screen`). On Linux a thread
//! shows them, through X11 or through the layer shell of Wayland. On macOS and Windows a
//! window belongs to the main thread of a program, so a second murmur shows them
//! (`child`, `served`).

mod boxes;
mod cards;
#[cfg(any(not(target_os = "linux"), test))]
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod child;
mod font;
mod numbers;
mod place;
mod press;
mod progress;
mod screen;
mod served;
#[cfg(target_os = "linux")]
mod shape;
mod sheet;
#[cfg(target_os = "linux")]
mod thread;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod x11;

use std::{io, process, sync::Arc};

use murmur_proto::{ScreenSettings, TransferAsk};

pub(crate) use boxes::BoxCard;
pub use place::{Bounds, corner};
pub(crate) use press::Press;
pub(crate) use progress::Progress;
pub(crate) use screen::Command;
pub use served::{Layer, Served};

use crate::DesktopError;

#[cfg(not(target_os = "linux"))]
use child::Child as Link;
#[cfg(target_os = "linux")]
use thread::Thread as Link;

/// What the cards need from the program.
#[derive(Clone)]
pub struct CardOptions {
    /// For all texts on them.
    pub font: &'static [u8],
    pub settings: ScreenSettings,
    /// Starts the murmur that shows them, where a thread cannot.
    pub program: fn() -> io::Result<process::Command>,
    /// Stops or fetches a file, in the room with this ID. Called from another thread.
    pub files: Arc<dyn Fn(String, TransferAsk) + Send + Sync>,
}

type OnPress = Arc<dyn Fn(Press) + Send + Sync>;

/// Whether this desktop can show cards at a place that the Human chose.
pub fn is_possible(display: Option<&str>) -> Result<(), DesktopError> {
    #[cfg(target_os = "linux")]
    return thread::open(display).map(|_| ());
    #[cfg(not(target_os = "linux"))]
    {
        let _ = display;
        Ok(())
    }
}

/// The cards on the screen. Dropping it takes them away.
pub(crate) struct Overlay(Link);

impl Overlay {
    pub fn start(
        display: Option<&str>,
        options: &CardOptions,
        pressed: OnPress,
    ) -> Result<Self, DesktopError> {
        Link::start(display, options, pressed).map(Self)
    }

    /// Without waiting for it.
    pub fn tell(&mut self, command: Command) {
        self.0.tell(command);
    }

    /// Returns whether it is on the screen now.
    pub fn show(&mut self, card: BoxCard) -> bool {
        self.0.ask(Command::Box { card })
    }

    /// Whether cards cannot be seen for now, as while a window is fullscreen.
    pub fn is_away(&self) -> bool {
        self.0.is_away()
    }
}
