//! The keys that copy and paste.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "desktop.not_running",
        "The background service starts a second part of murmur on your desktop. It shows notifications, and on some desktops it waits for the hotkeys. That part does not run.",
        &[
            "Run `murmur service restart` in a terminal of the desktop. If you start murmur by hand, run `murmur desktop` there as well.",
            "Wait a few seconds. Then run `murmur doctor`.",
        ],
    ),
    entry(
        "hotkey.not_installed",
        "This machine has no keys that copy and paste between machines. Each machine needs its own.",
        &[
            "Run `murmur hotkeys install`.",
            "Run `murmur hotkeys test` to see if the keys work.",
        ],
    ),
    entry(
        "hotkey.not_loaded",
        "The file with the keys is there, but i3 still uses its old settings.",
        &[
            "Run `i3-msg reload`.",
            "Run `murmur hotkeys test` to see if the keys work.",
        ],
    ),
    entry(
        "hotkey.repair",
        "murmur tried to set up or load the hotkeys, and that failed.",
        &["Run `murmur hotkeys install` yourself, and do what it tells you."],
    ),
];
