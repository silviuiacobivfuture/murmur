//! Messages of the Human to subagents.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "subagent.ended",
        "This subagent finished its work, stopped, or ended with its Claude. Only a subagent that works can get a message directly. Nothing was sent.",
        &[
            "Send the message again with `--through-agent`. The agent can wake a subagent that ended, and give it your words.",
            "Or write to the agent itself.",
        ],
    ),
    entry(
        "subagent.too_long",
        "A subagent gets your message between two steps of its work. Claude Code has a limit for texts that arrive this way. For murmur the limit is 7000 bytes, with 2 more for each line.",
        &[
            "Send a shorter text.",
            "If the subagent needs a long text, put it in a file on that machine. Then send the path.",
        ],
    ),
    entry(
        "subagent.unknown",
        "This agent has no subagent with that ID. Subagents that ended are in the list for 30 minutes.",
        &[
            "Run `murmur agents`. It shows the subagents of each agent, with their IDs.",
            "Copy the ID, or type the start of it.",
        ],
    ),
];
