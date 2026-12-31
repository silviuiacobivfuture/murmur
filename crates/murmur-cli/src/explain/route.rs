//! Messages without an address.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "route.empty",
        "The message is empty, so murmur cannot look for its agent.",
        &["Write something, or attach a file."],
    ),
    entry(
        "route.nobody",
        "murmur looks for an agent of yours in every room of this machine. There is none, or all of them block messages.",
        &[
            "Type `/murmur` in a Claude Code session to add it.",
            "`murmur agents` shows the agents and what they let through.",
        ],
    ),
    entry(
        "route.no_claude",
        "If a message has no address, a small Claude on this machine reads it and names the agent for it. This murmur cannot find a Claude to ask.",
        &["Choose the agent yourself, for example with `murmur send api@laptop \"...\"`."],
    ),
    entry(
        "route.failed",
        "murmur asked Claude Code on this machine who gets the message, and got no answer it could use. Nothing was sent. The error has what Claude Code said.",
        &[
            "Choose the agent yourself this time.",
            "Run `claude` in a terminal on that machine. It says if you have to log in.",
            "If your Claude Code is old, run `claude update`.",
        ],
    ),
];
