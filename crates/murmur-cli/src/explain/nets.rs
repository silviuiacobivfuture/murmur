//! Codes about trusted nets, and about typing the password for them.

use super::{Explanation, entry};

const LIST: &str = "Run `murmur net` to see the trusted nets and their machines.";

pub const ENTRIES: &[Explanation] = &[
    entry(
        "net.in_use",
        "The session is on this net, so the change would cut it off.",
        &[
            "Move the session first with `murmur net move <net>`.",
            "To take off this machine itself, do it on another one.",
        ],
    ),
    entry(
        "net.name_taken",
        "Another trusted net already has this name.",
        &["Choose another name.", LIST],
    ),
    entry(
        "net.no_login",
        "Tailscale on this machine has no working login for this net. murmur is back on the network it was on before.",
        &[
            "Log in with `tailscale login`. For a Headscale server add `--login-server <address>`. Your current login is kept.",
            "Then run `murmur net use <net>` again.",
        ],
    ),
    entry(
        "net.not_registered",
        "Each machine works only on the nets it is registered for, and this one is not registered for this net.",
        &[
            "On a machine that is in the session, run `murmur net allow <net> <machine>`.",
            "If the session moved while this machine was off, run `murmur net move <net>` here, then `murmur net use <net>`.",
        ],
    ),
    entry(
        "net.other",
        "A session belongs to one net, and this machine is on another. It neither connects nor answers until both match. Messages wait here.",
        &[
            LIST,
            "Switch this machine with `murmur net use <net>`.",
            "To bring the whole session here instead, run `murmur net move <net>`.",
        ],
    ),
    entry(
        "net.too_many",
        "A session can have 32 trusted nets.",
        &["Remove one with `murmur net remove <net>`."],
    ),
    entry(
        "net.unidentified",
        "murmur compares the server and name of the network, and Tailscale gave neither.",
        &[
            "Run `tailscale status` to see whether it is connected.",
            "Update Tailscale if it is old, then run `murmur doctor`.",
        ],
    ),
    entry("net.unknown", "No trusted net has this name.", &[LIST]),
    entry(
        "session.password_needs_terminal",
        "Changes to the trusted nets need the session password, typed by the Human. murmur never takes it from an option, a pipe or Claude Code, because an agent could use those too.",
        &[
            "Run the command yourself in a terminal, outside Claude Code and without --json.",
            "Or use the settings in the window or on the page.",
        ],
    ),
];
