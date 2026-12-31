//! The PIN.

use super::{Explanation, entry, network::NEW_PASSWORD};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "defaults.not_set",
        "You chose the default password or PIN of this machine for the new room, but there is none. No room was created.",
        &[
            "Type a password or a PIN for this room instead.",
            "Or set the default first, with `murmur defaults password` or `murmur defaults pin`.",
        ],
    ),
    entry(
        "defaults.old_needed",
        "Only somebody who knows a default password or PIN can change or remove it. Otherwise a program could choose what protects your next room.",
        &[
            "Run `murmur defaults password` or `murmur defaults pin` in a terminal. Type the current one first.",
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
        "The two PINs that you typed are different, so murmur did not use them.",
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
        "Somebody changed the room password on this machine and did not enter the old one. It lets machines join, but does not show that you ask for a PIN.",
        &[
            "Set the PIN on another machine of this room, with the new password. You can add one with `murmur join`.",
        ],
    ),
    entry(
        "pin.several_machines",
        "You were invited to this room, so you have no password for it. murmur cannot tell whether you or a program sets a PIN that also counts on your other machines.",
        &[
            "Remove your other machines from the room. Run `murmur pin set`. Then invite them again.",
        ],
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
            "If the error shows a time, wait for it. Then try again.",
            "If it is forgotten, run `murmur pin reset`. It asks for the room password instead.",
            "If somebody else changed it, type the room password in place of the PIN. This works to remove a machine, to change the password and to leave the room.",
            "If the password is forgotten too, nothing can prove who you are. The next steps delete the history. Stop murmur with `murmur service stop` on each machine. Delete its data folder there. Then run `murmur setup`.",
        ],
    ),
];
