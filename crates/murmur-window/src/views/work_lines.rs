//! The work of an agent as a flat list of lines, so that only the visible ones
//! have to be drawn however much is open.

use std::hash::{DefaultHasher, Hash, Hasher};

use murmur_core::Address;
use murmur_proto::Actor as Author;

use crate::{
    app::App,
    people,
    text::one_line,
    theme::Actor,
    work::track::{Id, Piece},
};

/// A line that opens what is below it.
pub struct Fold {
    pub glyph: &'static str,
    /// `None` for what is neither done by an agent nor by a tool.
    pub actor: Option<Actor>,
    pub title: String,
    pub about: String,
    /// Such as "1 failed". Empty if nothing did.
    pub failed: String,
    pub is_running: bool,
    pub at: Option<u64>,
    pub is_open: bool,
}

/// Where a text is: in which transcript, and its place there.
#[derive(Clone)]
pub struct At {
    pub track: Id,
    pub piece: usize,
}

pub enum What {
    Fold(Fold),
    /// Who said something, and that.
    Said {
        actor: Actor,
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

/// Who an entry is from, and more about them. `agent` is whose transcript it is in.
pub fn speaker(app: &App, agent: &str, piece: &Piece) -> (Actor, String, String) {
    match piece.entry.actor {
        Author::Human => return (Actor::Human, "You".into(), String::new()),
        Author::Agent => return (Actor::Agent, agent.into(), String::new()),
        Author::Teammate | Author::System => {}
    }
    let from = one_line(&piece.entry.name, 130);
    // As murmur names another Human to Claude.
    if let Some((person, _)) = from.split_once(", who is not your Human") {
        return (Actor::Guest, person.into(), String::new());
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
            let about = format!("{from}{}", people::of(human));
            (actor, model.words(&address), about)
        }
        None if from.is_empty() => (actor, "Another agent".into(), String::new()),
        None => (actor, from, String::new()),
    }
}
