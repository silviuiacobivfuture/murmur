//! Messages without an address.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "route.empty",
        "The message is empty, so murmur cannot look for its agent.",
        &["Write something, or attach a file."],
    ),
    entry(
        "route.nobody",
        "murmur looks for an agent of yours in every room of this machine. There is none, or all of them block messages.",
        &[
            "Type `/murmur` in a Claude Code session to add it.",
            "`murmur agents` shows the agents and what they let through.",
        ],
    ),
    entry(
        "route.no_claude",
        "If a message has no address, a small Claude on this machine reads it and names the agent for it. This murmur cannot find a Claude to ask.",
        &["Choose the agent yourself, for example with `murmur send api@laptop \"...\"`."],
    ),
    entry(
        "route.failed",
        "murmur asked Claude Code on this machine who gets the message, and got no answer it could use. Nothing was sent. The error has what Claude Code said.",
        &[
            "Choose the agent yourself this time.",
            "Run `claude` in a terminal on that machine. It says if you have to log in.",
            "If your Claude Code is old, run `claude update`.",
        ],
    ),
    entry(
        "route.away",
        "The router is the one agent that hands your messages on. It is off, or its Claude does not run now.",
        &[
            "`murmur router` says how it is, and what is missing.",
            "`murmur tell \"...\"` works without it too. murmur then finds the agent in another way.",
        ],
    ),
    entry(
        "route.not_router",
        "An agent wanted to hand on a message of yours. Only the present router can do that. So no other agent can write in your name, and also no router that was replaced.",
        &["There is nothing to do. `murmur router` shows which agent is the router."],
    ),
    entry(
        "route.only_human",
        "An agent asked for all your rooms, or for what you write to the router. An agent sees only its own room.",
        &["If you want to see it, use murmur outside of Claude Code."],
    ),
    entry(
        "route.not_allowed",
        "The router wanted to do more than it may. It sees who is there and hands your messages on. It cannot approve, change settings, give out tasks, or write to agents itself.",
        &["Do it yourself, or write to the lead of the room."],
    ),
    entry(
        "route.no_message",
        "The router can hand on only what you wrote to it. murmur found no such message with this ID. It can also be too old, so that murmur deleted it.",
        &["Write it again."],
    ),
    entry(
        "route.no_note",
        "The router did not say why it chose the agent. You and the agent have to see that.",
        &["There is nothing to do. The router tries again."],
    ),
    entry(
        "route.handed",
        "This agent has the message already. The router hands each message on once, and only you can send it to another agent.",
        &["Choose another agent for it with `murmur router move`."],
    ),
    entry(
        "route.not_there",
        "No agent of yours with this address is in the room, or it blocks messages.",
        &["`murmur router agents` lists all that can get a message."],
    ),
    entry(
        "route.room_away",
        "A message gets into a room through a machine of yours that is in it. None of them answers now.",
        &[
            "Turn on one of the machines of that room.",
            "If it is on, look at the chat with the router before you try again. The message can be there already.",
        ],
    ),
];
