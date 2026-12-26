//! Finds out how hotkeys are set where murmur runs.

use std::env;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Lines in its config.
    I3,
    /// Custom shortcuts in its settings, also on Ubuntu and Pop!_OS 22.04.
    Gnome,
    /// Custom shortcuts in its settings, on Pop!_OS 24.04 and others.
    Cosmic,
    /// The desktop asks the Human for them, as KDE and Hyprland do. Only while
    /// murmur's desktop part runs.
    Portal,
    /// Registered with the system by murmur's desktop part while it runs: macOS,
    /// Windows and every desktop on X11.
    System,
    /// There is no desktop here.
    Nowhere,
}

/// What is known about the desktop session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desktop {
    /// Its names, separated by colons, such as `ubuntu:GNOME`.
    pub name: String,
    pub wayland: bool,
    pub x11: bool,
    pub i3: bool,
}

impl Desktop {
    /// The one of this process. `i3` says whether i3 is running.
    pub fn current(i3: bool) -> Self {
        let set = |name: &str| env::var_os(name).is_some_and(|value| !value.is_empty());
        Self {
            name: env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            wayland: set("WAYLAND_DISPLAY"),
            x11: set("DISPLAY"),
            i3,
        }
    }

    pub fn place(&self) -> Place {
        if cfg!(any(target_os = "macos", windows)) {
            return Place::System;
        }
        let is = |wanted: &str| {
            let mut names = self.name.split(':');
            names.any(|name| name.eq_ignore_ascii_case(wanted))
        };
        // Leftover names of another desktop mean nothing without a display.
        match (self.wayland, self.x11) {
            (false, false) => Place::Nowhere,
            _ if self.i3 => Place::I3,
            _ if is("COSMIC") => Place::Cosmic,
            _ if is("GNOME") || is("Unity") => Place::Gnome,
            // Programs for X11 see only their own keys there.
            (true, _) => Place::Portal,
            (false, true) => Place::System,
        }
    }
}

impl Place {
    /// Whether murmur's desktop part must run for the keys to work.
    pub fn needs_listener(self) -> bool {
        matches!(self, Self::Portal | Self::System)
    }

    /// For people.
    pub fn name(self) -> &'static str {
        match self {
            Self::I3 => "i3",
            Self::Gnome => "GNOME",
            Self::Cosmic => "COSMIC",
            Self::Portal => "your desktop",
            Self::System if cfg!(target_os = "macos") => "macOS",
            Self::System if cfg!(windows) => "Windows",
            Self::System => "your desktop",
            Self::Nowhere => "this machine",
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn every_common_desktop_has_a_way() {
        // Its name, on Wayland, with i3.
        for (name, wayland, i3, place) in [
            ("i3", false, true, Place::I3),
            ("ubuntu:GNOME", true, false, Place::Gnome),
            ("pop:GNOME", false, false, Place::Gnome),
            ("GNOME-Classic:GNOME", false, false, Place::Gnome),
            ("COSMIC", true, false, Place::Cosmic),
            ("KDE", true, false, Place::Portal),
            ("Hyprland", true, false, Place::Portal),
            ("KDE", false, false, Place::System),
            ("X-Cinnamon", false, false, Place::System),
            ("XFCE", false, false, Place::System),
        ] {
            let desktop = Desktop {
                name: name.into(),
                wayland,
                x11: true,
                i3,
            };
            assert_eq!(desktop.place(), place, "{name}");
        }
        assert_eq!(Desktop::default().place(), Place::Nowhere);
    }
}
