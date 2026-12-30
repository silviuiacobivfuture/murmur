//! The PIN.

use super::{Explanation, entry, network::NEW_PASSWORD};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "defaults.not_set",
        "The new room was to take the default password or PIN of this machine, and there is none. No room was created.",
        &[
            "Type a password or a PIN for this room instead.",
            "Or set the default first, with `murmur defaults password` or `murmur defaults pin`.",
        ],
    ),
    entry(
        "defaults.old_needed",
        "A default password or PIN is only changed or removed by somebody who knows it. Otherwise a program could choose what protects your next room.",
        &[
            "Run `murmur defaults password` or `murmur defaults pin` in a terminal, and type the current one first.",
            "Your rooms do not depend on it. If you forgot it, type a password and a PIN for each new room.",
        ],
    ),
    entry(
        "defaults.other_room",
        "The first default password or PIN is set in the room of your page, or in your first room with a PIN. That PIN shows that it is you. Any program could create another room with a PIN of its own.",
        &["Go to the room that murmur names, or add `--room <name>` to the command."],
    ),
    entry(
        "control.locked",
        "A PIN is set for this room. Sending as yourself, approving, and changing policies, machines, phones or the password need it. murmur asks only on a terminal, so that an agent cannot answer.",
        &[
            "Run the command yourself in a terminal.",
            "Or use the murmur window or a paired phone.",
            "If the PIN is forgotten, run `murmur pin reset`.",
        ],
    ),
    entry(
        "pin.already_set",
        "The room has a PIN already. It is the same on all its machines.",
        &["Run `murmur pin change` or `murmur pin remove`."],
    ),
    entry(
        "pin.mismatch",
        "The new PIN was typed differently the second time, so it was not used.",
        &["Run the command again."],
    ),
    entry(
        "pin.needs_terminal",
        "murmur never accepts the PIN from an option, a variable, a file or a pipe, because an agent could use those too.",
        &["Run the command yourself in a terminal, outside Claude Code and without --json."],
    ),
    entry(
        "pin.not_set",
        "The room has no PIN to change or remove.",
        &["Run `murmur pin set` to set one."],
    ),
    entry(
        "pin.password_needed",
        "The first PIN needs the room password. Otherwise a program could choose a PIN, and then act as you on all of your machines.",
        &[
            "Run `murmur pin set` and enter the room password first.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "pin.password_replaced",
        "The room password was changed on this machine by somebody who did not enter the old one. It lets machines join, but does not show that you ask for a PIN.",
        &[
            "Set the PIN on another machine of this room, with the new password. You can add one with `murmur join`.",
        ],
    ),
    entry(
        "pin.several_machines",
        "You were invited to this room, so you have no password for it. murmur cannot tell whether you or a program sets a PIN that also counts on your other machines.",
        &["Remove your other machines from the room, run `murmur pin set`, and invite them again."],
    ),
    entry(
        "pin.too_short",
        "The PIN is too short to resist guessing.",
        &["Choose a longer one. Letters and words work too."],
    ),
    entry(
        "pin.wrong",
        "The PIN does not match the one set for this room. Each wrong attempt adds a delay.",
        &[
            "Try again, after the time shown, if any.",
            "If it is forgotten, run `murmur pin reset`. It asks for the room password instead.",
            "If the password is forgotten too, nothing can prove who you are. Stop murmur with `murmur service stop` and delete its data folder on each machine, then run `murmur setup`. This deletes the history.",
        ],
    ),
];
