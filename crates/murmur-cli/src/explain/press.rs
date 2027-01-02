//! The keys that murmur presses for the Human, and what was copied last.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "clipboard.no_files",
        "You asked murmur to save files in this folder, but you copied text last.",
        &[
            "Run `murmur paste`. Then paste the text as usual.",
            "Copy the files again. Then run `murmur paste --here`.",
        ],
    ),
    entry(
        "clipboard.not_saved",
        "murmur could not write the files that you copied into this folder.",
        &[
            "Check the free space and your permissions for the folder.",
            "Go to another folder. Then run `murmur paste --here` again.",
        ],
    ),
    entry(
        "press.failed",
        "murmur could not press the keys for copy or paste.",
        &[
            "Press the keys for paste yourself. The clipboard is ready.",
            "Run `murmur doctor`.",
        ],
    ),
    entry(
        "press.held",
        "You held the keys for more than 3 seconds. murmur presses nothing while you hold a key.",
        &["Press the keys of murmur again, and release them."],
    ),
    entry(
        "press.impossible",
        "This desktop does not let murmur press keys. The clipboard is ready.",
        &["Press the keys for paste yourself."],
    ),
    entry(
        "press.moved",
        "You went to another window before the paste was ready, so murmur pressed nothing there.",
        &["Go to the window where you want it. Then press the keys for paste."],
    ),
    entry(
        "press.no_focus",
        "No window had the focus, so there was no place to paste.",
        &["Click in the window where you want it. Then press the keys for paste."],
    ),
];
