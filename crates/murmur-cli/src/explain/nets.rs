//! Codes about trusted nets, and about typing the password for them.

use super::{Explanation, entry};

const LIST: &str = "Run `murmur net` to see the trusted nets and their machines.";

pub const ENTRIES: &[Explanation] = &[
    entry(
        "net.already_there",
        "The room and all its machines are on this net already.",
        &[LIST],
    ),
    entry(
        "net.in_use",
        "A room is on this net, so the change would cut it off. It can also be a room on another of your machines.",
        &[
            "Move the room first with `murmur net move <net>`.",
            "To take off this machine itself, do it on another one.",
        ],
    ),
    entry(
        "net.moving",
        "murmur moves one room after the other, and one still moves. A machine that does not come goes back after two minutes.",
        &[
            "Run `murmur net` to see how far it is.",
            "Try again when it is over.",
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
            "On a machine that is in the room, run `murmur net allow <net> <machine>`.",
            "If the room moved while this machine was off, run `murmur net move <net>` here. Then run `murmur net use <net>`.",
        ],
    ),
    entry(
        "net.not_seen",
        "murmur adds a net only if one of your machines is in it. This net is not among the new ones.",
        &[
            "Run `murmur net` to see the new nets.",
            "Switch to the net once on the machine that is signed in to it.",
        ],
    ),
    entry(
        "net.nothing_to_take_back",
        "Only the last move can be taken back, once, and only on the machine where it began.",
        &["To move the room again, run `murmur net move <net>`."],
    ),
    entry(
        "net.other",
        "A room belongs to one net, and this machine is on another. It neither connects nor answers until both match. Messages wait here.",
        &[
            LIST,
            "Switch this machine with `murmur net use <net>`.",
            "To bring the whole room here instead, run `murmur net move <net>`.",
        ],
    ),
    entry(
        "net.preview_old",
        "Something changed after murmur showed what the move does. Your yes was for something else.",
        &["Look at it again with `murmur net move <net>`, then say yes."],
    ),
    entry(
        "net.start_elsewhere",
        "The machine where you move the room has to come along. It must reach the other machines on the new net, or they go back.",
        &[
            LIST,
            "Sign in to the new net on this machine with `tailscale login`.",
            "Or move the room on a machine that is signed in to that net.",
        ],
    ),
    entry(
        "net.too_many",
        "You can have 32 trusted nets.",
        &["Remove one with `murmur net remove <net>`."],
    ),
    entry(
        "net.unidentified",
        "murmur compares the server and name of the network, and Tailscale gave neither.",
        &[
            "Run `tailscale status` to see whether it is connected.",
            "If Tailscale is old, update it. Then run `murmur doctor`.",
        ],
    ),
    entry("net.unknown", "No trusted net has this name.", &[LIST]),
    entry(
        "room.password_needs_terminal",
        "Changes to the trusted nets need your murmur password. murmur asks for it on a terminal, never in Claude Code.",
        &[
            "Run the command yourself in a terminal, outside Claude Code and without --json.",
            "Or use the settings in the window or on the page.",
        ],
    ),
];
