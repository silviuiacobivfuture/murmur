//! The one check of every name that somebody gives: to an agent, a machine, a
//! room and so on. The engine decides with it. Screens use it while somebody
//! types, and the page has the same function in `naming.js`. `tests/names.txt`
//! holds the cases that both have to pass.

mod error;
mod kept;

pub use kept::{RESERVED, is_humans, is_murmurs, is_reserved, is_routers};

use crate::{Label, is_hidden};

/// The longest name, in characters.
pub const MAX_NAME: usize = 63;

/// The group of every agent in a room, `@all`.
pub const EVERYBODY: &str = "all";

/// What gets a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Agent,
    Machine,
    Room,
    Human,
    Net,
    Phone,
    Template,
}

impl Named {
    pub fn word(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Machine => "machine",
            Self::Room => "room",
            Self::Human => "Human",
            Self::Net => "net",
            Self::Phone => "device",
            Self::Template => "template",
        }
    }

    /// A name to propose when nothing of what was typed is of use.
    fn example(self) -> &'static str {
        match self {
            Self::Agent => "api",
            Self::Machine => "desk",
            Self::Room => "home",
            Self::Human => "ann",
            Self::Net => "office",
            Self::Phone => "phone",
            Self::Template => "build",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    /// With how many characters it has.
    TooLong(usize),
    /// The first one that no name can have.
    Character(char),
    /// At the beginning or the end.
    Hyphen,
    /// Only the lead can have it.
    Reserved,
    /// What murmur says itself is shown under this name.
    Murmurs,
    Humans,
    /// Only the one agent that is in no room can have it.
    Routers,
    /// `@all` is every agent.
    Everybody,
    /// By whom, if that is known and says more than the name.
    Taken(Option<String>),
    /// Another Human decides about it.
    NotYours,
    /// It has this name already.
    Same,
}

/// Why a name is refused, with one that would be accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameError {
    pub what: Named,
    pub typed: String,
    pub problem: NameProblem,
    pub free: Option<Label>,
}

/// What is known where a name is given.
#[derive(Debug, Clone, Copy)]
pub struct NameCheck<'a> {
    what: Named,
    taken: &'a [Label],
    now: Option<&'a Label>,
    leads: bool,
    routes: bool,
    is_old: bool,
}

/// The name of something that may be there already. It can have a name from before
/// that nothing new can get.
pub fn known_name(what: Named, typed: &str) -> Result<Label, NameError> {
    NameCheck::new(what).old().check(typed)
}

/// Checks only the name itself. Whether it is taken needs a [`NameCheck`].
pub fn check_name(what: Named, typed: &str) -> Result<Label, NameError> {
    NameCheck::new(what).check(typed)
}

impl<'a> NameCheck<'a> {
    pub fn new(what: Named) -> Self {
        Self {
            what,
            taken: &[],
            now: None,
            leads: false,
            routes: false,
            is_old: false,
        }
    }

    /// The names that others have.
    pub fn taken(self, taken: &'a [Label]) -> Self {
        Self { taken, ..self }
    }

    /// The name it has now, which then is no change.
    pub fn now(self, now: &'a Label) -> Self {
        Self {
            now: Some(now),
            ..self
        }
    }

    /// It may be there already, with a name that nothing new can get.
    pub fn old(self) -> Self {
        Self {
            is_old: true,
            ..self
        }
    }

    /// Whether this agent leads the room, and so may be called lead.
    pub fn leads(self, leads: bool) -> Self {
        Self { leads, ..self }
    }

    /// Whether this agent is the router.
    pub fn routes(self, routes: bool) -> Self {
        Self { routes, ..self }
    }

    pub fn check(&self, typed: &str) -> Result<Label, NameError> {
        let typed = typed.trim();
        let refuse = |problem| {
            Err(NameError {
                what: self.what,
                typed: typed.into(),
                problem,
                free: self.propose(typed),
            })
        };
        if typed.is_empty() {
            return refuse(NameProblem::Empty);
        }
        let is_wrong = |c: &char| !matches!(c, 'a'..='z' | '0'..='9' | '-');
        if let Some(wrong) = typed.chars().find(is_wrong) {
            return refuse(NameProblem::Character(wrong));
        }
        if typed.starts_with('-') || typed.ends_with('-') {
            return refuse(NameProblem::Hyphen);
        }
        let Ok(name) = typed.parse::<Label>() else {
            return refuse(NameProblem::TooLong(typed.len()));
        };
        if self.now == Some(&name) {
            return refuse(NameProblem::Same);
        }
        if self.is_for_lead(name.as_str()) {
            return refuse(NameProblem::Reserved);
        }
        if self.is_for_murmur(name.as_str()) {
            return refuse(NameProblem::Murmurs);
        }
        if self.is_for_human(name.as_str()) {
            return refuse(NameProblem::Humans);
        }
        if self.is_for_router(name.as_str()) {
            return refuse(NameProblem::Routers);
        }
        if self.is_for_everybody(name.as_str()) {
            return refuse(NameProblem::Everybody);
        }
        if self.taken.contains(&name) {
            return refuse(NameProblem::Taken(None));
        }
        Ok(name)
    }

    fn is_for_lead(&self, name: &str) -> bool {
        self.what == Named::Agent && !self.leads && is_reserved(name)
    }

    /// Only of what can seem to say or do something.
    fn is_for_murmur(&self, name: &str) -> bool {
        use Named::{Agent, Human, Machine};
        !self.is_old && matches!(self.what, Agent | Machine | Human) && is_murmurs(name)
    }

    /// A person can be called that, but nothing that works for them.
    fn is_for_human(&self, name: &str) -> bool {
        use Named::{Agent, Machine};
        !self.is_old && matches!(self.what, Agent | Machine) && is_humans(name)
    }

    fn is_for_router(&self, name: &str) -> bool {
        self.what == Named::Agent && !self.is_old && !self.routes && is_routers(name)
    }

    fn is_for_everybody(&self, name: &str) -> bool {
        self.what == Named::Agent && !self.is_old && name == EVERYBODY
    }

    /// A name that is free, and as close as possible to what was typed.
    pub fn propose(&self, typed: &str) -> Option<Label> {
        let mut base = slug(typed);
        if base.is_empty()
            || self.is_for_lead(&base)
            || self.is_for_murmur(&base)
            || self.is_for_human(&base)
            || self.is_for_router(&base)
            || self.is_for_everybody(&base)
        {
            base = self.what.example().into();
        }
        free_name(&base, |name| {
            self.taken.contains(name) || self.now == Some(name)
        })
    }
}

/// What of a text can be in a name. May be empty.
pub fn slug(text: &str) -> String {
    let mut slug = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(MAX_NAME);
    slug.truncate(slug.trim_end_matches('-').len());
    slug
}

/// `base`, or with the lowest number that makes it free.
pub fn free_name(base: &str, is_taken: impl Fn(&Label) -> bool) -> Option<Label> {
    let numbered = |n: u32| match n {
        1 => base.parse().ok(),
        n => {
            let end = format!("-{n}");
            let start = base.get(..base.len().min(MAX_NAME - end.len()))?;
            format!("{}{end}", start.trim_end_matches('-')).parse().ok()
        }
    };
    (1..=100_000)
        .map_while(numbered)
        .find(|name| !is_taken(name))
}

/// A character as people can see it.
fn visible(c: char) -> String {
    match c {
        ' ' => "A space".into(),
        c if c.is_control() || c.is_whitespace() || is_hidden(c) => {
            format!("The hidden character U+{:04X}", u32::from(c))
        }
        c => format!("\"{c}\""),
    }
}
