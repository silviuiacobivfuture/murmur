//! Uses the clipboard of Wayland where that is possible, else the one of X11.

use super::{Clip, Source, wayland, x11_read, x11_write};
use crate::DesktopError;

pub(super) fn read(display: Option<&str>) -> Result<Clip, DesktopError> {
    // An X11 display was asked for if it has a name.
    let on_wayland = display.is_none().then(wayland::read).flatten();
    on_wayland.unwrap_or_else(|| x11_read::read(display))
}

/// What was marked or copied last.
pub(super) fn latest(display: Option<&str>) -> Result<(Clip, Source), DesktopError> {
    let on_wayland = display.is_none().then(wayland::read).flatten();
    match on_wayland {
        Some(read) => read.map(|clip| (clip, Source::Copied)),
        None => x11_read::latest(display),
    }
}

/// Changes with each copy. `None` if nobody can tell.
pub(super) fn stamp(display: Option<&str>) -> Option<u64> {
    let on_x11 = display.is_some() || !wayland::is_possible();
    on_x11.then(|| x11_read::stamp(display)).flatten()
}

/// How the clipboard is read here, and the names of the formats on offer.
pub(super) fn offered(display: Option<&str>, source: Source) -> (&'static str, Vec<String>) {
    let on_wayland = display.is_none().then(wayland::offered).flatten();
    match on_wayland {
        Some(formats) => ("Wayland", formats.unwrap_or_default()),
        None => (
            "X11",
            x11_read::offered(display, source).unwrap_or_default(),
        ),
    }
}

pub(super) enum Owner {
    Wayland(wayland::Owner),
    X11(x11_write::Owner),
}

impl Owner {
    pub fn new(display: Option<&str>) -> Result<Self, DesktopError> {
        if display.is_none() && wayland::is_possible() {
            return Ok(Self::Wayland(wayland::Owner::default()));
        }
        x11_write::Owner::new(display).map(Self::X11)
    }

    /// The next contents take the place of what is marked as well, where that is possible.
    pub fn also_marked(&mut self) {
        if let Self::X11(owner) = self {
            owner.also_marked();
        }
    }

    pub fn write(&mut self, clip: Clip) -> Result<(), DesktopError> {
        match self {
            Self::Wayland(owner) => owner.write(clip),
            Self::X11(owner) => owner.write(clip),
        }
    }

    pub fn wait(&self) {
        match self {
            Self::Wayland(owner) => owner.wait(),
            Self::X11(owner) => owner.wait(),
        }
    }
}
