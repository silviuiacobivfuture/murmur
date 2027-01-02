//! What can go wrong when murmur looks for who gets a message.

use std::fmt;

use murmur_core::{Address, Diagnostic};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteError {
    Empty,
    Nobody,
    NoClaude,
    /// What Claude Code said.
    Failed(String),
    /// The Human wrote to the router, and none runs.
    Away,
    /// Only the router hands on.
    NotRouter,
    /// An agent asked for what only the Human may see.
    OnlyHuman,
    /// The router asked for something else.
    NotForRouter,
    /// No message of the Human to the router has this ID.
    NoMessage,
    NoNote,
    /// Who has it already.
    Handed(Address),
    /// No agent of the Human in that room has this address and takes messages.
    NotThere(Address),
    /// No machine in that room is on.
    RoomAway,
}

impl fmt::Display for RouteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("there is nothing to send"),
            Self::Nobody => f.write_str("no agent can get this message"),
            Self::NoClaude => f.write_str("murmur cannot choose who gets a message here"),
            Self::Failed(why) => write!(f, "Claude did not choose who gets it: {why}"),
            Self::Away => f.write_str("no router runs now"),
            Self::NotRouter => f.write_str("only the router hands messages on"),
            Self::OnlyHuman => f.write_str("only the Human can see this"),
            Self::NotForRouter => f.write_str("the router may not do this"),
            Self::NoMessage => f.write_str("the Human wrote no such message to the router"),
            Self::NoNote => f.write_str("the note is empty"),
            Self::Handed(to) => write!(f, "{to} has this message already"),
            Self::NotThere(to) => write!(f, "{to} is not in that room, or blocks messages"),
            Self::RoomAway => f.write_str("no machine that is on is in that room"),
        }
    }
}

impl std::error::Error for RouteError {}

impl Diagnostic for RouteError {
    fn code(&self) -> &'static str {
        match self {
            Self::Empty => "route.empty",
            Self::Nobody => "route.nobody",
            Self::NoClaude => "route.no_claude",
            Self::Failed(_) => "route.failed",
            Self::Away => "route.away",
            Self::NotRouter => "route.not_router",
            Self::OnlyHuman => "route.only_human",
            Self::NotForRouter => "route.not_allowed",
            Self::NoMessage => "route.no_message",
            Self::NoNote => "route.no_note",
            Self::Handed(_) => "route.handed",
            Self::NotThere(_) => "route.not_there",
            Self::RoomAway => "route.room_away",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Empty => "the message has no text and no files",
            Self::Nobody => "none of your rooms on this machine has an agent that takes messages",
            Self::NoClaude => "a small Claude on this machine chooses, and murmur has none to ask",
            Self::Failed(_) => "murmur asks Claude Code on this machine, with your login",
            Self::Away => "it is off, or its Claude did not start yet",
            Self::NotRouter => "it does so in the name of the Human, and there is only one",
            Self::OnlyHuman => "an agent sees its own room, and not what you write to the router",
            Self::NotForRouter => {
                "it only looks who is there and hands on messages; everything else belongs to the \
                 Human or to the lead of a room"
            }
            Self::NoMessage => "only what the Human wrote to the router goes on, word for word",
            Self::NoNote => "the agent and the Human have to see why it was chosen",
            Self::Handed(_) => "the router hands each message on once",
            Self::NotThere(_) => "it left, has another name, or takes no messages",
            Self::RoomAway => "a message goes through a machine that is in the room",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Empty => "write something or attach a file",
            Self::Nobody => "type `/murmur` in a Claude Code session, then try again",
            Self::NoClaude => "choose the agent yourself",
            Self::Failed(_) => {
                "choose the agent yourself; if it repeats, run `claude update` and `claude` there"
            }
            Self::Away => "send it without the router, or see `murmur router`",
            Self::NotRouter => "use the tool `send`, which says that the message is from you",
            Self::OnlyHuman => "open murmur outside of Claude Code",
            Self::NotForRouter => "tell the Human where they can do it, or hand their message on",
            Self::NoMessage => "use the ID of a message that murmur showed as the Human's",
            Self::NoNote => "say in one sentence why this agent is the right one",
            Self::Handed(_) => "the Human can send it to another agent, from their chat",
            Self::NotThere(_) => "look at the list of agents again, and choose another one",
            Self::RoomAway => "choose an agent of another room, or turn on one of its machines",
        }
        .into()
    }
}
