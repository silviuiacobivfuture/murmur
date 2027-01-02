//! The window.

use super::{Explanation, entry};

const AGAIN: &str = "Try again.";
const DOCTOR: &str = "Run `murmur doctor`.";

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "window.agent",
        "The machine of this agent answered with something that this version of murmur cannot read.",
        &["Run `murmur update --everywhere`, so that all your machines have the same version."],
    ),
    entry(
        "window.already_open",
        "The murmur window is open, but i3 could not bring it to the front.",
        &["Close the window. Then open it again."],
    ),
    entry(
        "window.background",
        "The window could not start its background work.",
        &[AGAIN, DOCTOR],
    ),
    entry(
        "window.busy",
        "The window has more actions waiting than it can hold.",
        &["Wait a moment. Then repeat the last action."],
    ),
    entry(
        "window.checks",
        "A check of the project stops this task. The message says which check.",
        &[
            "Open the task. Do what it says.",
            "Or change the checks of the project: open Tasks, then the project, then Checks.",
        ],
    ),
    entry(
        "window.folder",
        "A folder was dropped on the window. murmur sends single files.",
        &["Pack the folder into one file, or choose the files in it."],
    ),
    entry(
        "window.lock",
        "The window could not check whether another one is open.",
        &["Check that you own the folder of the murmur socket."],
    ),
    entry(
        "window.message",
        "The message that you wanted to go to is not in this conversation. The time to keep it can be over, or it was to somebody else.",
        &[
            "Look for it in the other conversations.",
            "Or run `murmur history`.",
        ],
    ),
    entry(
        "window.open",
        "The window could not be opened on this display.",
        &[DOCTOR],
    ),
    entry(
        "window.preferences",
        "The window's settings could not be saved. It still works, but forgets them when it closes.",
        &["Check the permissions and free space of murmur's settings folder."],
    ),
];
