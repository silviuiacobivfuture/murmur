//! Uses the clipboard of Wayland where that is possible, else the one of X11.

use std::{sync::mpsc::Receiver, time::Duration};

use super::{
    Clip, Source, wayland, wayland_order, wayland_pass, x11_pass, x11_read, x11_times, x11_write,
};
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

/// Something on the clipboard for a moment.
pub(super) enum Passing {
    /// Of a desktop that murmur cannot ask in its own way, so what was there is not put back.
    Simple(wayland::Owner),
    Wayland(wayland_pass::Passing),
    X11(x11_pass::Passing),
}

impl Passing {
    pub fn new(display: Option<&str>, and_marked: bool) -> Result<Self, DesktopError> {
        if display.is_none() && wayland::is_possible() {
            if let Some(passing) = wayland_pass::Passing::new(and_marked) {
                return Ok(Self::Wayland(passing));
            }
            let mut owner = wayland::Owner::default();
            owner.also_marked = and_marked;
            return Ok(Self::Simple(owner));
        }
        x11_pass::Passing::new(display, and_marked).map(Self::X11)
    }

    pub fn save(&mut self) -> Result<bool, DesktopError> {
        match self {
            Self::Simple(_) => Ok(false),
            Self::Wayland(passing) => passing.save().map(|()| true),
            Self::X11(passing) => passing.save().map(|()| true),
        }
    }

    pub fn reads(&self, by: Option<u64>) -> Option<Receiver<()>> {
        match self {
            Self::Simple(_) => None,
            // Nobody can tell who it was.
            Self::Wayland(passing) => Some(passing.reads()),
            Self::X11(passing) => Some(passing.reads(by)),
        }
    }

    pub fn offer(&mut self, clip: Clip) -> Result<(), DesktopError> {
        match self {
            Self::Simple(owner) => owner.write(clip),
            Self::Wayland(passing) => passing.offer(clip),
            Self::X11(passing) => passing.offer(&clip),
        }
    }

    pub fn put_back(&mut self, seen: Option<u64>) -> Result<bool, DesktopError> {
        match self {
            Self::Simple(_) => Ok(false),
            Self::Wayland(passing) => passing.put_back(seen),
            Self::X11(passing) => passing.put_back(seen),
        }
    }

    pub fn is_secret(&self) -> bool {
        match self {
            Self::Simple(_) => false,
            Self::Wayland(passing) => passing.is_secret(),
            Self::X11(passing) => passing.is_secret(),
        }
    }

    pub fn wait(&self, limit: Option<Duration>) {
        match self {
            Self::Simple(owner) => owner.wait(),
            Self::Wayland(passing) => passing.wait(limit),
            Self::X11(passing) => passing.wait(limit),
        }
    }
}
