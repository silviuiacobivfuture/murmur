//! Texts that tell agents how to work.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "context.too_long",
        "A text for agents has at most 4000 characters. Agents read it each time they start, and that costs tokens.",
        &[
            "Make the text shorter. Keep what the agent cannot find out itself.",
            "Put details in a file of the project, and name that file in the text.",
        ],
    ),
    entry(
        "context.note_too_long",
        "A reason, or a note with an answer, has at most 500 characters.",
        &["Make it shorter."],
    ),
    entry(
        "context.empty",
        "The proposal adds to a text, but it has no words.",
        &["Write what the agent has to know."],
    ),
    entry(
        "context.same",
        "The text would be the same as before, so murmur changed nothing.",
        &["You do not have to do anything."],
    ),
    entry(
        "context.changed",
        "Somebody wrote another text after you looked. murmur did not write over it.",
        &[
            "Run `murmur context show room --versions` to see all versions. Put the name of your text in place of `room`.",
            "Write your text again, with what is new in the other one.",
        ],
    ),
    entry(
        "context.unproven",
        "You wrote the text for all of your agents with a PIN. This room has no PIN, so murmur cannot tell that you want to change it.",
        &[
            "Change the text in a room that has a PIN.",
            "To protect this room too, run `murmur pin set`.",
        ],
    ),
    entry(
        "context.no_version",
        "murmur keeps the last 20 versions of each text. The one that you named is not among them.",
        &["Run `murmur context show room --versions` to see them."],
    ),
    entry(
        "context.not_yours",
        "Each Human writes the texts for their own agents. This agent belongs to another Human of the room.",
        &["Ask for a change with `murmur context propose api@desk \"...\"`. Its Human decides."],
    ),
    entry(
        "context.no_proposal",
        "The proposal is not there any more. Somebody withdrew it, a newer one replaced it, or its agent left the room.",
        &["Run `murmur requests` to see what waits."],
    ),
    entry(
        "context.answered",
        "This proposal has an answer already, perhaps from another machine. The first answer counts.",
        &["Run `murmur requests` to see what still waits."],
    ),
    entry(
        "context.repeated",
        "The other Human refused the same proposal less than a day ago.",
        &["Talk to the other Human first, or propose another text."],
    ),
    entry(
        "context.too_many",
        "You made 10 proposals for agents of other Humans in one day. That is the limit.",
        &["Try again tomorrow, or talk to the other Human."],
    ),
    entry(
        "context.only_humans",
        "An agent can propose texts only to its own Human. It cannot ask for a change of an agent that belongs to another Human.",
        &["Propose it yourself with `murmur context propose api@desk \"...\"`."],
    ),
    entry(
        "context.no_claude",
        "Claude Code writes these texts with you. This machine has none, and no other machine of yours in this room can help now.",
        &[
            "Install Claude Code on this machine, or switch on a machine that has it.",
            "Update murmur on the other machine, if it has another version.",
            "Or write the text yourself with `murmur context edit room`.",
        ],
    ),
    entry(
        "context.not_logged_in",
        "murmur asks Claude with your login. Claude Code says that it has none on that machine.",
        &["Run `claude` in a terminal there and log in. Then try again."],
    ),
    entry(
        "context.wish",
        "Claude writes from your words. They are missing, or they have more than 2000 characters.",
        &["Say in a few sentences what the agents have to know or do."],
    ),
    entry(
        "context.help_too_long",
        "The text that you gave to Claude is much longer than a text for agents can be.",
        &["Make the text shorter first."],
    ),
    entry(
        "context.no_folder",
        "Claude can only look at the folder of one agent, and that folder has to exist.",
        &["Ask again without `--folder`."],
    ),
    entry(
        "context.help_away",
        "The folder of the agent is on another machine. That machine is off, or it has another version of murmur.",
        &["Switch that machine on and update murmur there, or ask again without `--folder`."],
    ),
    entry(
        "context.help_busy",
        "Claude helps with three texts on that machine already. More at once would slow your agents down.",
        &["Wait until one of them is ready, or stop one."],
    ),
    entry(
        "context.help_stopped",
        "You stopped Claude, or closed what asked for the text. murmur saved nothing.",
        &["Ask again when you want it."],
    ),
    entry(
        "context.help_failed",
        "Claude Code gave no text that murmur could use. The error has what Claude Code said. murmur saved nothing.",
        &[
            "Try again.",
            "If it fails again, run `claude` in a terminal on that machine and look at what it says.",
            "If your Claude Code is old, run `claude update`.",
        ],
    ),
];
