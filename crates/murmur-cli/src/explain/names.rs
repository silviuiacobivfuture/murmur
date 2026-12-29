//! Names of agents, machines, rooms, teams and so on. All have the same rules.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "agent.name_reserved",
        "Only the lead of a room can be called lead. Names that look the same, such as 1ead, count too.",
        &[
            "Choose another name, such as the one that the message proposes.",
            "If this agent should lead the room, run `murmur lead <agent@machine>` first. That is for the Human to decide.",
        ],
    ),
    entry(
        "agent.name_freed",
        "Only the agent that leads the room can be called lead. This one does not lead, so murmur gave it its former name, or one of its own. This also happens once after the update from 0.3. Its teams, settings and messages went with it. murmur tells you for a day.",
        &[
            "There is nothing to do. Give it another name if you like, in the window or on the page.",
        ],
    ),
    entry(
        "agent.renamed",
        "The agent has another name now. Its teams, settings and messages went with it.",
        &["Use the new name, which the message gives."],
    ),
    entry(
        "name.character",
        "The name has a character that no name can have. The message says which one. Some look like normal letters, or cannot be seen at all, for example after pasting.",
        &[
            "Use only a to z, digits and hyphens. Capital letters are not possible.",
            "Take the free name that the message proposes, or type another one.",
        ],
    ),
    entry(
        "name.empty",
        "No name was typed.",
        &[
            "Type a name of 1 to 63 lowercase letters, digits or hyphens.",
            "Take the free name that the message proposes, or type another one.",
        ],
    ),
    entry(
        "name.hyphen",
        "A name cannot start or end with a hyphen.",
        &["Take the hyphen away."],
    ),
    entry(
        "name.not_yours",
        "This belongs to another Human, who alone gives it a name.",
        &[
            "Ask them to rename it.",
            "`murmur humans` shows whose machine it is.",
        ],
    ),
    entry(
        "name.reserved",
        "Only murmur itself can be called murmur, so that you and your agents can tell what it says from what an agent, a machine, a team or a person says. Names that look the same, such as rnurmur, count too. For the same reason no agent, machine or team can be called human.",
        &[
            "Choose another name, such as the one that the message proposes.",
            "Something can have such a name from before version 0.4.0. It goes on working. Give it another one: an agent with `/murmur <name>` in its Claude, a machine with `murmur machines rename`, a team in its settings.",
        ],
    ),
    entry(
        "name.same",
        "It has this name already, so nothing changed.",
        &["There is nothing to do. If you meant another agent, machine or room, name that one."],
    ),
    entry(
        "name.too_long",
        "The name has more than 63 characters.",
        &["Shorten it."],
    ),
    entry(
        "phone.name_taken",
        "Another device is already called this.",
        &["Take the free name that the message proposes, or type another one."],
    ),
    entry(
        "team.name_taken",
        "The room already has a team with this name.",
        &["Take the free name that the message proposes, or type another one."],
    ),
    entry(
        "template.name_taken",
        "The room already has a template with this name.",
        &["Save it under another name, or replace the one that is there."],
    ),
];
