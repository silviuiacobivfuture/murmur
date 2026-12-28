//! The PIN.

use super::{Explanation, entry, network::NEW_PASSWORD};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "control.locked",
        "A PIN is set for this session. Sending as yourself, approving, and changing policies, machines, phones or the password need it. murmur asks only on a terminal, so that an agent cannot answer.",
        &[
            "Run the command yourself in a terminal.",
            "Or use the murmur window or a paired phone.",
            "If the PIN is forgotten, run `murmur pin reset`.",
        ],
    ),
    entry(
        "pin.already_set",
        "The session has a PIN already. It is the same on all its machines.",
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
        "The session has no PIN to change or remove.",
        &["Run `murmur pin set` to set one."],
    ),
    entry(
        "pin.password_needed",
        "The first PIN needs the session password. Otherwise a program could choose a PIN, and then act as you on all of your machines.",
        &[
            "Run `murmur pin set` and enter the session password first.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "pin.password_replaced",
        "The session password was changed on this machine by somebody who did not enter the old one. It lets machines join, but does not show that you ask for a PIN.",
        &[
            "Set the PIN on another machine of this session, with the new password. You can add one with `murmur join`.",
        ],
    ),
    entry(
        "pin.several_machines",
        "You were invited to this session, so you have no password for it. murmur cannot tell whether you or a program sets a PIN that also counts on your other machines.",
        &[
            "Remove your other machines from the session, run `murmur pin set`, and invite them again.",
        ],
    ),
    entry(
        "pin.too_short",
        "The PIN is too short to resist guessing.",
        &["Choose a longer one. Letters and words work too."],
    ),
    entry(
        "pin.wrong",
        "The PIN does not match the one set for this session. Each wrong attempt adds a delay.",
        &[
            "Try again, after the time shown, if any.",
            "If it is forgotten, run `murmur pin reset`. It asks for the session password instead.",
            "If the password is forgotten too, nothing can prove who you are. Stop murmur with `murmur service stop` and delete its data folder on each machine, then run `murmur setup`. This deletes the history.",
        ],
    ),
];
