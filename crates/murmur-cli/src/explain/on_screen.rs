//! What murmur shows on the screen by itself.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "desktop.no_places",
        "Your desktop lets no program choose a place on the screen. GNOME on Wayland is one of them. murmur uses the notifications of the desktop instead, also for the progress of files.",
        &["There is nothing to do. The place of notifications is in the settings of your desktop."],
    ),
];
