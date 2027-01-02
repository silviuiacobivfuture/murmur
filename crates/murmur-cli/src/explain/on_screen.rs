//! What murmur shows on the screen by itself.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "desktop.no_places",
        "Your desktop lets no program choose a place on the screen. GNOME on Wayland is one of them. murmur uses the notifications of the desktop instead, also for the progress of files.",
        &["There is nothing to do. The place of notifications is in the settings of your desktop."],
    ),
    entry(
        "desktop.not_running",
        "The part of murmur that shows notifications and boxes does not answer. It runs as `murmur desktop`, and starts with murmur.",
        &[
            "Run `murmur service restart` on that machine, then try again.",
            "If you start murmur by hand, run `murmur desktop` in your desktop session as well.",
        ],
    ),
];
