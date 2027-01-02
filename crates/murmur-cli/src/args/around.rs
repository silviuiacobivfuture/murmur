//! People on the same net who share no room with this Human.

use clap::{Args, Subcommand};

use super::{ShareTime, Switch, Yes, share::time};

pub const AROUND: &str = "\
Examples:
  murmur around                                    Who and which rooms are there
  murmur around find-me on --as ann                Others can see your name
  murmur around show-room on --room shop           Others can see this room
  murmur around ask-join shop --why \"I do the tests\"
  murmur around ask-agent bo --why \"Check my plan\" --for 2h
  murmur around accept 3f9a2c                      Your yes to a request

Others see nothing of you until you turn it on.";

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct Around {
    #[command(subcommand)]
    pub command: Option<AroundWhat>,
}

#[derive(Debug, Subcommand)]
pub enum AroundWhat {
    /// Look for people and rooms on your net
    List,
    /// Show your name to others on your net, or hide it
    FindMe {
        #[arg(value_enum)]
        to: Switch,
        /// The name that they see
        #[arg(long = "as", value_name = "NAME")]
        name: Option<String>,
        #[command(flatten)]
        yes: Yes,
    },
    /// Show this room to others on your net, or hide it; only its owner can
    ShowRoom {
        #[arg(value_enum)]
        to: Switch,
        #[command(flatten)]
        yes: Yes,
    },
    /// Ask the owner of a room to let you in
    AskJoin {
        /// The name of the room, as `murmur around` shows it
        room: String,
        /// Why you want to join; the owner reads it before they decide
        #[arg(long, value_name = "TEXT")]
        why: String,
        /// Your name in that room [default: your name here]
        #[arg(long = "as", value_name = "NAME")]
        name: Option<String>,
        /// The owner, if more than one room has this name
        #[arg(long, value_name = "NAME")]
        owner: Option<String>,
    },
    /// Ask a person who is not in your room for one of their agents
    AskAgent {
        person: String,
        /// What you need the agent for; they read it before they decide
        #[arg(long, value_name = "TEXT")]
        why: String,
        /// How long you need it, such as 30m, 8h or 7d, or `until-ended`
        #[arg(long = "for", value_name = "TIME", value_parser = time, default_value = "until-ended")]
        time: ShareTime,
        #[command(flatten)]
        yes: Yes,
    },
    /// List what you asked others, and what they ask you
    Requests,
    /// Say yes to a request
    Accept {
        /// The ID of the request, from `murmur around requests`
        id: String,
        #[command(flatten)]
        yes: Yes,
    },
    /// Say no to a request
    Refuse {
        id: String,
        /// Why not; they can read it
        #[arg(long, value_name = "TEXT", default_value = "")]
        why: String,
        /// Also take no more requests of this person
        #[arg(long)]
        block: bool,
    },
    /// Enter the room that you asked for, after its owner said yes
    Enter {
        id: String,
        /// The name of this machine in that room
        #[arg(long, value_name = "NAME")]
        machine: Option<String>,
    },
    /// Take your request back, or put an answer away
    TakeBack { id: String },
    /// List the people whose requests you do not take
    Blocked,
    /// Take the requests of a person again
    Unblock {
        /// As `murmur around blocked` shows it
        source: String,
    },
}
