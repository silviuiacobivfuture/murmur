//! What the Human sets and runs in an agent that is there.

use clap::{Args, ValueEnum};
use murmur_proto::{Effort, Tune};

pub const MODEL: &str = "\
Examples:
  murmur agents model api@laptop                     Which one it uses
  murmur agents model api@laptop opus --effort high
  murmur agents model api@laptop --usual             Back to its own
  murmur agents model api@laptop haiku --subagents   All its subagents
  murmur agents model api@laptop haiku --subagent a3f0

It counts from the next step of the agent. If the Claude of the agent is too old for
that, murmur starts it again. The conversation stays, and murmur asks you first.
For new agents of a room: `murmur room model`. For the router: `murmur router`.";

pub const RUN: &str = "\
Examples:
  murmur agents run api@laptop /compact
  murmur agents run api@laptop \"/compact keep the API\"
  murmur agents run api@laptop /context --no-wait

`murmur agents commands api@laptop` lists the commands that this agent has. A command
runs when the turn of the agent is over. What it says comes back here and into the
chat of the agent.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum EffortWord {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl EffortWord {
    pub fn effort(self) -> Effort {
        match self {
            Self::Low => Effort::Low,
            Self::Medium => Effort::Medium,
            Self::High => Effort::High,
            Self::Xhigh => Effort::Xhigh,
            Self::Max => Effort::Max,
        }
    }
}

/// A model and an effort, or back to the usual ones.
#[derive(Debug, Clone, Default, Args)]
pub struct Wanted {
    /// How hard it thinks
    #[arg(long, value_enum, value_name = "EFFORT")]
    pub effort: Option<EffortWord>,
    /// Back to what Claude Code uses there
    #[arg(long, conflicts_with = "effort")]
    pub usual: bool,
}

impl Wanted {
    /// What is new, over what there was. `None` if nothing was asked for.
    pub fn over(&self, model: Option<&String>, before: &Tune) -> Option<Tune> {
        if self.usual {
            return Some(Tune::default());
        }
        let new = Tune {
            model: model.cloned(),
            effort: self.effort.map(EffortWord::effort),
        };
        (!new.is_empty()).then(|| new.or(before))
    }
}

#[derive(Debug, Args)]
#[command(after_help = MODEL)]
pub struct Model {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    /// Such as opus, sonnet, haiku, or a full name [default: show the one of now]
    #[arg(conflicts_with = "usual")]
    pub model: Option<String>,
    #[command(flatten)]
    pub wanted: Wanted,
    /// Set what the subagents of this agent use
    #[arg(long, conflicts_with = "subagent")]
    pub subagents: bool,
    /// Set what one running subagent uses, by the start of its ID
    #[arg(long, value_name = "ID")]
    pub subagent: Option<String>,
    /// Start the agent again without a question, if that is necessary
    #[arg(short, long)]
    pub yes: bool,
}

#[derive(Debug, Args)]
pub struct RoomModel {
    /// Such as opus, sonnet, haiku, or a full name [default: show the one of now]
    #[arg(conflicts_with = "usual")]
    pub model: Option<String>,
    #[command(flatten)]
    pub wanted: Wanted,
}

#[derive(Debug, Args)]
#[command(after_help = RUN)]
pub struct Run {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    /// The command with its slash, and the words after it
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
    /// Do not wait for what it says
    #[arg(long)]
    pub no_wait: bool,
    /// For /clear: begin the new conversation without a question
    #[arg(short, long)]
    pub yes: bool,
}

pub const CLEAR: &str = "\
Examples:
  murmur agents clear api@laptop
  murmur agents clear api@laptop Look at the open tasks of shop

The agent forgets its conversation. It keeps its name, room, roles, tasks and notes. If it
works, this happens when its turn is over. It is the same as /clear.";

#[derive(Debug, Args)]
pub struct Compact {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    /// What the summary must keep
    pub words: Vec<String>,
    /// Do not wait for the end
    #[arg(long)]
    pub no_wait: bool,
}

#[derive(Debug, Args)]
#[command(after_help = CLEAR)]
pub struct Clear {
    #[arg(value_name = "AGENT@MACHINE")]
    pub agent: String,
    /// What the agent reads first in the new conversation
    pub words: Vec<String>,
    /// Begin without a question
    #[arg(short, long)]
    pub yes: bool,
    /// Do not wait until it is done
    #[arg(long)]
    pub no_wait: bool,
}
