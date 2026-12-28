//! Several rooms on one machine, and several Humans in one room.

use super::{Explanation, entry};

const ROOMS: &str = "Run `murmur status` to see the rooms of this machine.";

pub const ENTRIES: &[Explanation] = &[
    entry(
        "agent.elsewhere",
        "A machine can be in several rooms, but each agent works in only one of them.",
        &[
            "Keep it where it is, or move it by typing `/murmur move <room>` in that Claude.",
            ROOMS,
        ],
    ),
    entry(
        "invite.gone",
        "An invitation works once, for one day, and only until it is cancelled.",
        &["Ask for a new one. The Human who invites you makes it with `murmur invite <name>`."],
    ),
    entry(
        "invite.invalid",
        "An invitation is one long word that begins with murmur-. A letter is wrong or missing.",
        &["Copy all of it again, and paste it when `murmur accept` asks for it."],
    ),
    entry(
        "invite.joins_inviter",
        "This invitation is for another machine of the person who made it. They could then read its messages and decide for its agents.",
        &[
            "If you made it yourself, run `murmur accept` and confirm that.",
            "If somebody else sent it, ask them to run `murmur invite` with your name.",
        ],
    ),
    entry(
        "invite.name_needed",
        "The others in a room see who invited them, so you need a name.",
        &["Run `murmur invite <their name> --as <your name>`."],
    ),
    entry(
        "invite.own_machine",
        "Machines of the Human who owns a room join it with the room password.",
        &[
            "On your other machine, run `murmur join`.",
            "To invite somebody else, run `murmur invite <their name>`.",
        ],
    ),
    entry(
        "invite.password_needed",
        "Only the Human knows the room password. So no agent can let somebody in.",
        &["Run `murmur invite <name>` in a terminal, and type the password there."],
    ),
    entry(
        "invite.pin_needed",
        "In a room that you were invited to you have no password. The PIN shows that it is you, and not an agent, who adds a machine.",
        &["Run `murmur pin set`, then `murmur invite` again."],
    ),
    entry(
        "invite.too_many",
        "A machine keeps 32 open invitations.",
        &["Run `murmur humans` to see them, and `murmur invite --cancel <name>` to end one."],
    ),
    entry(
        "human.unknown",
        "No invited Human in this room has that name.",
        &["Run `murmur humans` to see who is in the room."],
    ),
    entry(
        "room.name_taken",
        "This machine is in a room with that name already.",
        &["Choose another name for the new one."],
    ),
    entry(
        "room.unknown",
        "This machine is in no room with that name or ID.",
        &[ROOMS],
    ),
    entry(
        "web.elsewhere",
        "All rooms of a machine share one web page. It is protected by the PIN of the room that it belongs to.",
        &["Choose that room, enter its PIN, then do it again."],
    ),
    entry(
        "web.pair_there",
        "Without a PIN, only the machine that serves the page makes codes for phones. Otherwise a program on any of your machines could let a phone in.",
        &[
            "Run `murmur web pair` on the machine that is named.",
            "Or set a PIN with `murmur pin set`. Then every machine can make a code.",
        ],
    ),
    entry(
        "web.first_pin",
        "In a room that you were invited to, the first PIN cannot be set on the page. A lost phone could otherwise bring machines into the room in your name.",
        &["On the computer, run `murmur pin set`. With several rooms, add --room and the name."],
    ),
    entry(
        "human.name_taken",
        "Names must differ, so that you can tell people apart.",
        &["Choose another name."],
    ),
    entry(
        "human.not_yours",
        "Each Human decides about their own machines and agents: what may reach them, restarts and updates.",
        &["Ask the Human it belongs to. `murmur machines` shows who that is."],
    ),
    entry(
        "human.owner_only",
        "Only the Human who owns a room changes its nets, its password and its lead.",
        &[
            "Ask them to do it.",
            "For a room of your own, run `murmur room new <name>`.",
        ],
    ),
    entry(
        "agent.unknown",
        "There is no agent with that address. Names follow the title of the Claude session, so they can change.",
        &[
            "Run `murmur agents` to see the current addresses.",
            "One that is missing joins when its own Human types /murmur in it.",
        ],
    ),
    entry(
        "team.shared",
        "The team has agents of other Humans. Yours would get everything that they write to it, so the owner of the room decides who is in it.",
        &[
            "Ask the owner to run `murmur teams add <team> <agent@machine>` with the address of your agent.",
            "Or create a team of your own agents, with another name.",
        ],
    ),
    entry(
        "human.too_many",
        "A room can have 64 Humans.",
        &["Create another room for the others."],
    ),
];
