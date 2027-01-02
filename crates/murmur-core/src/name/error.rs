//! What people read about a name that is refused.

use std::fmt;

use super::{MAX_NAME, NameCheck, NameError, NameProblem, Named, visible};
use crate::{Diagnostic, Label};

impl NameError {
    /// The same as `new`, for what only the engine can know.
    pub fn taken(what: Named, name: &Label, by: Option<String>, taken: &[Label]) -> Self {
        let mut all = taken.to_vec();
        all.push(name.clone());
        Self {
            what,
            typed: name.to_string(),
            problem: NameProblem::Taken(by),
            free: NameCheck::new(what).taken(&all).propose(name.as_str()),
        }
    }

    /// For below a field where the name is typed: also what could be typed.
    pub fn hint(&self) -> String {
        match &self.free {
            Some(free) => format!("{self}. {free} is free"),
            None => self.to_string(),
        }
    }

    pub fn not_yours(what: Named, name: &str) -> Self {
        Self {
            what,
            typed: name.into(),
            problem: NameProblem::NotYours,
            free: None,
        }
    }
}

/// One sentence, short enough to stand below a field.
impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { what, typed, .. } = self;
        let word = what.word();
        match &self.problem {
            NameProblem::Empty => f.write_str("Type a name"),
            NameProblem::TooLong(count) => {
                write!(f, "A name has at most {MAX_NAME} characters, not {count}")
            }
            NameProblem::Character(c) => write!(
                f,
                "{} cannot be in a name, only a to z, digits and hyphens",
                visible(*c)
            ),
            NameProblem::Hyphen => f.write_str("A name cannot start or end with a hyphen"),
            NameProblem::Reserved => f.write_str("Only the lead of a room can be called lead"),
            NameProblem::Murmurs => f.write_str("Only murmur itself can be called murmur"),
            NameProblem::Humans => f.write_str("Only the Human can be called human"),
            NameProblem::Routers => f.write_str("Only the router can be called router"),
            NameProblem::Everybody => f.write_str("@all is every agent, so none can be called all"),
            NameProblem::Taken(Some(by)) => write!(f, "{by} is already called {typed}"),
            NameProblem::Taken(None) => write!(f, "Another {word} is already called {typed}"),
            NameProblem::NotYours => write!(f, "{typed} belongs to another Human"),
            NameProblem::Same => f.write_str("This is its name already"),
        }
    }
}

impl std::error::Error for NameError {}

impl Diagnostic for NameError {
    fn code(&self) -> &'static str {
        match &self.problem {
            NameProblem::Empty => "name.empty",
            NameProblem::TooLong(_) => "name.too_long",
            NameProblem::Character(_) => "name.character",
            NameProblem::Hyphen => "name.hyphen",
            NameProblem::Reserved => "agent.name_reserved",
            NameProblem::Murmurs
            | NameProblem::Humans
            | NameProblem::Routers
            | NameProblem::Everybody => "name.reserved",
            NameProblem::NotYours => "name.not_yours",
            NameProblem::Same => "name.same",
            NameProblem::Taken(_) => match self.what {
                Named::Agent => "agent.name_taken",
                Named::Machine => "machine.name_taken",
                Named::Room => "room.name_taken",
                Named::Human => "human.name_taken",
                Named::Net => "net.name_taken",
                Named::Phone => "phone.name_taken",
                Named::Template => "template.name_taken",
            },
        }
    }

    fn why(&self) -> String {
        match &self.problem {
            NameProblem::Empty
            | NameProblem::TooLong(_)
            | NameProblem::Character(_)
            | NameProblem::Hyphen => {
                "names are 1 to 63 lowercase letters, digits or hyphens, and cannot start or end \
                 with a hyphen"
            }
            NameProblem::Reserved => {
                "otherwise nobody could tell which agent leads, so the name goes with the role"
            }
            NameProblem::Murmurs => {
                "otherwise nobody could tell what murmur says from what an agent or a person says"
            }
            NameProblem::Humans => {
                "otherwise nobody could tell what the Human says from what an agent says"
            }
            NameProblem::Routers => "it is the one agent that hands on your messages to others",
            NameProblem::Taken(_) => match self.what {
                Named::Agent => "agent names are unique on each machine",
                Named::Machine => "machine names are unique in a room",
                Named::Room => "two rooms of one machine would be hard to tell apart",
                Named::Human => "names must differ, so that you can tell people apart",
                _ => "names must differ within a room",
            },
            NameProblem::Everybody => "a message to @all goes to every agent of the room",
            NameProblem::NotYours => "each Human decides about their own machines and agents",
            NameProblem::Same => "nothing would change",
        }
        .into()
    }

    fn fix(&self) -> String {
        let free = self.free.as_ref();
        let such = free.map_or_else(String::new, |free| format!(", such as {free}"));
        match &self.problem {
            NameProblem::Reserved => format!(
                "choose another name{such}; or give the agent the role with \
                 `murmur lead <agent@machine>`, which the Human decides"
            ),
            NameProblem::NotYours => "ask them to do it".into(),
            _ => format!("choose another name{such}"),
        }
    }
}
