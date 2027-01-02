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
        &["Copy all of it again. When `murmur accept` asks for it, paste it."],
    ),
    entry(
        "invite.joins_inviter",
        "This invitation is for another machine of the person who made it. They could then read its messages and decide for its agents.",
        &[
            "If you made it yourself, run `murmur accept`. Confirm that there.",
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
        "Machines of the Human who owns a room join it after a login with the murmur password.",
        &[
            "On your other machine, run `murmur join`.",
            "To invite somebody else, run `murmur invite <their name>`.",
        ],
    ),
    entry(
        "invite.password_needed",
        "Only you know your murmur password. So no agent can let somebody in.",
        &["Run `murmur invite <name>` in a terminal. Type your murmur password there."],
    ),
    entry(
        "invite.pin_needed",
        "In a room that you were invited to you have no password. The PIN shows that it is you, and not an agent, who adds a machine.",
        &["Run `murmur pin set`. Then run `murmur invite` again."],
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
        &["Choose that room. Enter its PIN. Then do it again."],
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
        &["On the machine, run `murmur pin set`. With several rooms, add --room and the name."],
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
        "share.no_such_guest",
        "Access to your agents in a room is for another person who is in this room.",
        &["`murmur invite NAME` invites them. `murmur status` shows who is in the room."],
    ),
    entry(
        "share.expired",
        "The owner gave you access to their room for a time, and that time is over.",
        &["Ask the owner for access again. Your own agents in the room stay."],
    ),
    entry(
        "share.level",
        "The owner chose what you may do in their room: view only, view and answer, or full access. This needs more.",
        &["Ask the owner to change your access, or to do it for you."],
    ),
    entry(
        "share.no_access",
        "The owner ended your access to their room. They can do that at any time.",
        &["Ask the owner if you still need it. Your own agents in the room stay."],
    ),
    entry(
        "share.other_machine",
        "The owner gives access for each machine. This one is not included.",
        &["Ask the owner to share the room again with this machine."],
    ),
    entry(
        "person.is_you",
        "`murmur person` is for other people in the room. This name is your own.",
        &["Run `murmur humans` to see who else is there."],
    ),
    entry(
        "person.you_blocked",
        "You chose to get nothing from this person. So you could not see an answer.",
        &["Run `murmur person unblock <name>`. Then write again."],
    ),
    entry(
        "wish.reason",
        "A request for an agent needs a reason. The other person decides by it. It can have 500 \
         characters.",
        &["Say in one or two sentences what the agent is for."],
    ),
    entry(
        "wish.too_many",
        "3 requests to one person can wait at once. You can ask a person 10 times in a day.",
        &[
            "Wait until the person answers.",
            "Or take a request back with `murmur person end <id>`.",
        ],
    ),
    entry(
        "wish.over",
        "This request was answered or taken back. Or nobody answered it in 7 days.",
        &[
            "Run `murmur person requests` to see what became of it.",
            "To get an agent, ask again.",
        ],
    ),
    entry(
        "human.too_many",
        "A room can have 64 Humans.",
        &["Create another room for the others."],
    ),
];
