//! Settings of one machine that are changed from another one.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "control.away",
        "The machine is offline. murmur keeps small settings until it is back, such as notifications. It does not keep changes that could surprise you later.",
        &[
            "Switch the machine on, then try again.",
            "`murmur machines` shows which machines are there.",
        ],
    ),
    entry(
        "control.busy",
        "The program on that machine does one thing after the other, and the one before is not finished. This can be a test of the hotkeys.",
        &["Wait a minute, then try again."],
    ),
    entry(
        "control.by_hand",
        "Somebody started the background service of that machine by hand. murmur cannot start it again, because nothing would start it after it ends.",
        &["Run `murmur service enable` on that machine. After that, this works from afar."],
    ),
    entry(
        "control.choose_room",
        "Each room has its own PIN. The PIN of this room shows nothing about the other one.",
        &[
            "Run the command again with `--room` and the name of the other room, and without `--on`.",
        ],
    ),
    entry(
        "control.full",
        "Changes wait on this machine for a machine that is off. There are too many of them.",
        &[
            "`murmur machines waiting` shows them.",
            "Take back those that you do not need with `murmur machines waiting --take-back <id>`.",
        ],
    ),
    entry(
        "control.no_claude",
        "The machine looked for this Claude session and did not find it. Somebody closed it, or it is an agent of that room already.",
        &["Run `murmur room agents` for that machine again, and choose from the new list."],
    ),
    entry(
        "control.no_pin",
        "A PIN shows that it is you who changes another machine, and not a program. This room has none.",
        &["Run `murmur pin set`, then try again."],
    ),
    entry(
        "control.no_program",
        "Only the murmur program can do this, and the background service of that machine runs without it.",
        &["Run `murmur service enable` on that machine."],
    ),
    entry(
        "control.no_trial",
        "The machine tries no other network now. It went back already, or it stays where it is.",
        &["Run `murmur net` with `--on` and the name of the machine to see where it is."],
    ),
    entry(
        "control.not_allowed",
        "You decide for each machine if your other machines may change its settings. For this one you did not say yes.",
        &[
            "Run `murmur machines allow on --on laptop`, with the name of the machine.",
            "The first time, murmur asks for the PIN and for the password of the room.",
        ],
    ),
    entry(
        "control.not_offered",
        "A machine takes only its own settings from another one. This is something else, or it is not safe from afar.",
        &["Do it on that machine itself. `murmur ssh` opens a terminal there."],
    ),
    entry(
        "control.not_yet",
        "The machine said that it changes its network, and did not begin yet.",
        &["Wait a moment. murmur asks again by itself."],
    ),
    entry(
        "control.not_your_room",
        "Another Human owns this room. You were invited, so you do not have its password.",
        &["Run `murmur invite` here. It gives you an invitation for your other machine."],
    ),
    entry(
        "control.other_room",
        "That machine is in another room too, and that room has its own PIN. The PIN that you typed shows nothing about it.",
        &[
            "On that machine, run `murmur machines allow-control on` once with `--room` and the name of the other room.",
            "Then run it once more for the room that both machines are in.",
        ],
    ),
    entry(
        "control.password_needed",
        "That machine has a default password or PIN already. The old one must not travel, so the password of the room shows that it is you.",
        &["Run the command again in a terminal, and type the password of the room."],
    ),
    entry(
        "control.silent",
        "The machine began, but it did not say how it ended. The change can be there.",
        &[
            "Look at the machine with `murmur config`, with `--on` and its name.",
            "Run `murmur doctor` for it in the same way.",
        ],
    ),
    entry(
        "control.unknown",
        "No change with this ID waits. The machine got it, you took it back, or it was older than 7 days.",
        &["`murmur machines waiting` shows those that wait."],
    ),
    entry(
        "control.went_back",
        "The machine changed to another network, but none of your machines reached it there. So it went back by itself.",
        &[
            "Let your other machine work on that network too: `murmur net`.",
            "Then try again, and change the network of your other machine directly after that.",
        ],
    ),
    entry(
        "window.move",
        "An agent could not go back to the room where it was, because its new room does not show it yet.",
        &["Open the new room. When the agent is there, move it from there."],
    ),
];
