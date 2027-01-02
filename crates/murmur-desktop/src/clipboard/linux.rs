//! Uses the clipboard of Wayland where that is possible, else the one of X11.

use std::sync::mpsc::Receiver;

use super::{Clip, Source, wayland, wayland_order, x11_read, x11_times, x11_write};
use crate::DesktopError;

pub(super) fn read(display: Option<&str>) -> Result<Clip, DesktopError> {
    // An X11 display was asked for if it has a name.
    let on_wayland = display
        .is_none()
        .then(|| wayland::read(Source::Copied))
        .flatten();
    on_wayland.unwrap_or_else(|| x11_read::read(display))
}

/// What was marked or copied last.
pub(super) fn latest(display: Option<&str>) -> Result<(Clip, Source), DesktopError> {
    let order = display.is_none().then(wayland_order::seen).flatten();
    if order.is_some_and(|order| order.marked_last)
        && let Some(Ok(clip)) = wayland::read(Source::Marked)
    {
        return Ok((clip, Source::Marked));
    }
    let on_wayland = display.is_none().then(|| wayland::read(Source::Copied));
    match on_wayland.flatten() {
        Some(read) => read.map(|clip| (clip, Source::Copied)),
        None => x11_read::latest(display),
    }
}

/// Changes with each copy. `None` if nobody can tell.
pub(super) fn stamp(display: Option<&str>) -> Option<u64> {
    match display.is_some() || !wayland::is_possible() {
        true => x11_read::stamp(display),
        false => wayland_order::seen().map(|order| order.copies),
    }
}

/// Keeps in mind whether something was marked or copied last, until the desktop ends.
pub fn watch(display: Option<&str>) -> Result<(), DesktopError> {
    match display.is_some() || !wayland::is_possible() {
        true => x11_times::watch(display),
        false => wayland_order::watch(),
    }
}

/// How the clipboard is read here, and the names of the formats on offer.
pub(super) fn offered(display: Option<&str>, source: Source) -> (&'static str, Vec<String>) {
    let on_wayland = display
        .is_none()
        .then(|| wayland::offered(source))
        .flatten();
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
        match self {
            Self::Wayland(owner) => owner.also_marked = true,
            Self::X11(owner) => owner.also_marked(),
        }
    }

    /// Wayland does not say when a program reads.
    pub fn reads(&self) -> Option<Receiver<()>> {
        match self {
            Self::Wayland(_) => None,
            Self::X11(owner) => Some(owner.reads()),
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
