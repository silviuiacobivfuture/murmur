//! Limits of agents, and rules that end by themselves.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "limit.by_hand",
        "An agent, or a program that it started, tried to change a limit or the end of a rule. Only you can do that. Otherwise an agent could take away what holds it back.",
        &[
            "Run `murmur limit` yourself in a terminal, outside Claude Code.",
            "Or use the window or the page.",
        ],
    ),
    entry(
        "limit.not_reached",
        "You let an agent go on, but it does not wait at that limit. It went on meanwhile, or somebody changed the limit.",
        &["`murmur limit` shows who waits at a limit."],
    ),
    entry(
        "limit.number",
        "This limit cannot be so large. A percentage ends at 100, and a time ends at a week.",
        &["Choose a smaller number.", "Or write `off` for no limit."],
    ),
    entry(
        "limit.one_agent",
        "You set for one agent how many agents work at once. That makes no sense, because one agent is always one.",
        &[
            "Leave out the name of the agent. Then the limit counts for the room.",
            "Or add `--all-rooms`.",
        ],
    ),
    entry(
        "rule.end",
        "A rule cannot end like that. The time is in the past or more than a year away, or the task is not open in this room.",
        &[
            "Choose a time that comes, such as `--for 2h`.",
            "For a task, choose an open one from `murmur tasks`.",
        ],
    ),
];
