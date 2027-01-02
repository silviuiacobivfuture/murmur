//! The keys that murmur presses for the Human, and what was copied last.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "clipboard.no_files",
        "You asked murmur to save files in this folder, but you copied text last.",
        &[
            "Run `murmur paste`. Then press Ctrl+V in a text field (Cmd+V on a Mac).",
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
        "press.elevated",
        "The window in front runs as administrator. Windows lets murmur press no keys there.",
        &["Press Ctrl+V yourself. The clipboard is ready."],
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
        "press.not_allowed",
        "macOS lets a program press keys only after you allow it. Until then, press Cmd+C \
         before the key for copy, and Cmd+V after the key for paste.",
        &[
            "Open System Settings, Privacy & Security, Accessibility. Switch murmur on.",
            "If murmur is on already, for example after an update, switch it off and on again.",
        ],
    ),
    entry(
        "press.no_focus",
        "No window had the focus, so there was no place to paste.",
        &["Click in the window where you want it. Then press the keys for paste."],
    ),
    entry(
        "press.off",
        "\"Paste where the cursor is\" is off on this machine, so murmur only fills the clipboard.",
        &[
            "Press the keys for paste yourself.",
            "To switch it on, run `murmur config set paste-at-cursor on`.",
        ],
    ),
    entry(
        "press.stream",
        "Moonlight shows another computer. It kept the key of murmur on this one.",
        &[
            "Run `murmur hotkeys`. It says what to change.",
            "Or set \"Capture system keyboard shortcuts\" to \"always\" in Moonlight, and press the key again.",
            "To copy on this computer, go to another window first.",
        ],
    ),
    entry(
        "stream.none",
        "Moonlight shows this machine of yours, but it sees no stream of Sunshine now.",
        &[
            "Look if the stream still runs.",
            "Sunshine must use its usual port. murmur sees no stream on another one.",
        ],
    ),
    entry(
        "stream.not_found",
        "murmur passes a key on only if one machine of yours is surely the one that Moonlight \
         shows.",
        &[
            "Look if that machine is in murmur and online: `murmur status`.",
            "Start the stream with the address or the murmur name of that machine.",
        ],
    ),
    entry(
        "stream.off",
        "That machine takes no keys of murmur from a stream. Somebody switched this off.",
        &["Run `murmur config set stream-keys on` on that machine."],
    ),
];
