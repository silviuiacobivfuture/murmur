//! The work of an agent as a flat list of lines, so that only the visible ones
//! have to be drawn however much is open.

use std::hash::{DefaultHasher, Hash, Hasher};

use murmur_core::Address;
use murmur_proto::Actor as Author;

use crate::{
    app::App,
    looks::{Who, Whose},
    people,
    text::one_line,
    theme::Actor,
    work::track::{Id, Piece},
};

/// A line that opens what is below it.
#[derive(Default)]
pub struct Fold {
    pub glyph: &'static str,
    /// `None` for what is neither done by an agent nor by a tool.
    pub actor: Option<Actor>,
    pub title: String,
    pub about: String,
    /// Such as "1 failed". Empty if nothing did.
    pub failed: String,
    pub is_running: bool,
    /// What the agent waits for, such as "Waits for your yes". Empty if it does not.
    pub waits: &'static str,
    /// It is over, and it worked.
    pub is_done: bool,
    pub at: Option<u64>,
    pub is_open: bool,
}

/// Where a text is: in which transcript, and its place there.
#[derive(Clone)]
pub struct At {
    pub track: Id,
    pub piece: usize,
}

impl Fold {
    /// All of it in words, for those who cannot see it.
    pub fn words(&self) -> String {
        let parts = [&self.title, &self.about, &self.failed];
        let parts = parts.into_iter().filter(|part| !part.is_empty());
        let mut words = parts.cloned().collect::<Vec<_>>().join(", ");
        if !self.waits.is_empty() {
            words = format!("{words}, {}", self.waits.to_lowercase());
        } else if self.is_running {
            words += ", running";
        } else if self.is_done {
            words += ", done";
        }
        words
    }
}

pub enum What {
    Fold(Fold),
    /// Who said something, and that.
    Said {
        actor: Actor,
        who: Who,
        name: String,
        about: String,
        at: At,
    },
    /// A fault that Claude Code reports.
    Fault(At),
    Text {
        at: At,
        is_thought: bool,
    },
    /// What the use of a tool changed in a file.
    Change(At),
    /// The whole message that an agent sent to another one.
    Sent(At),
    /// The name of what follows.
    Part {
        name: String,
        is_bad: bool,
    },
    Note(String),
    /// A text with its formats.
    Spoken(String),
    /// What the agent is doing now, in the layout herdr.
    Runs(String),
    Faint(String),
    Warn(String),
    /// What comes before, with a button if it does not load by itself.
    Earlier {
        track: Id,
        is_busy: bool,
        is_button: bool,
    },
    /// A subagent whose transcript was not found.
    Lost {
        track: Id,
        step: String,
    },
    /// Before the first prompt that is known.
    TypedFrom {
        is_busy: bool,
    },
    EarlierTalks {
        is_button: bool,
    },
    Talk(usize),
    /// What the Human wrote to a subagent.
    Told(super::subagent::Told),
    Prompt(usize),
}

pub struct Line {
    /// Its place. Stays the same whatever comes before or after.
    pub key: String,
    /// Changes when it may need another height.
    pub stamp: u64,
    /// The bars at its left, and whether each is that of a subagent.
    pub rails: Vec<bool>,
    pub what: What,
}

#[derive(Default)]
pub struct Lines {
    pub all: Vec<Line>,
    /// The subagents whose steps are among them.
    pub subagents: Vec<String>,
    /// There is more before the first one.
    pub has_more: bool,
}

pub fn stamp(parts: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

impl Lines {
    pub fn push(&mut self, key: String, rails: &[bool], stamp: u64, what: What) {
        self.all.push(Line {
            key,
            stamp,
            rails: rails.to_vec(),
            what,
        });
    }
}

/// The place that says whether a hidden text is shown.
pub fn secret(piece: &Piece) -> String {
    format!("secret {}", piece.key)
}

/// What the height of a text depends on.
pub fn stamp_of(piece: &Piece, is_shown: bool) -> u64 {
    stamp((piece.parts, &piece.broken, piece.is_busy, is_shown))
}

/// Who an entry is from.
pub struct Speaker {
    pub actor: Actor,
    pub who: Who,
    pub name: String,
    /// More about them.
    pub about: String,
}

impl Speaker {
    fn new(actor: Actor, who: impl Into<Who>, name: impl Into<String>) -> Self {
        Self {
            actor,
            who: who.into(),
            name: name.into(),
            about: String::new(),
        }
    }

    /// The agent whose work is shown.
    pub fn agent(app: &App, name: &str) -> Self {
        let who = app.work.who.as_ref();
        let who = who.map(|who| app.model.look_of(who, None));
        let whose = who.map_or(Whose::Gone, |who| who.whose);
        // The title above says whose it is.
        Self::new(Actor::Agent, whose, name)
    }
}

/// `agent` is whose transcript it is in.
pub fn speaker(app: &App, agent: &str, piece: &Piece) -> Speaker {
    match piece.entry.actor {
        Author::Human => return Speaker::new(Actor::Human, Whose::Me, "You"),
        Author::Agent => return Speaker::agent(app, agent),
        Author::Teammate | Author::System => {}
    }
    let from = one_line(&piece.entry.name, 130);
    // As murmur names another Human to Claude.
    if let Some((person, _)) = from.split_once(", who is not your Human") {
        return Speaker::new(Actor::Guest, Whose::Guest, person);
    }
    let model = &app.model;
    let address = from.parse::<Address>().ok();
    let machine = address.as_ref().and_then(|address| {
        let machines = &model.status.as_ref()?.machines;
        machines.iter().find(|m| m.name == address.machine)
    });
    let human = machine.and_then(people::other);
    let actor = match human {
        Some(_) => Actor::Guest,
        None => Actor::Peer,
    };
    match address {
        Some(address) => {
            let who = model.look_of(&address, human.map(Into::into));
            let name = model.words(&address);
            Speaker {
                about: from,
                ..Speaker::new(actor, who, name)
            }
        }
        None if from.is_empty() => Speaker::new(actor, Whose::Gone, "Another agent"),
        None => Speaker::new(actor, Whose::Gone, from),
    }
}
