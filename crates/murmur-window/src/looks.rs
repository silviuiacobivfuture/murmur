//! Whose something is: of the lead, of an agent of this Human, of an agent of another
//! person, or of the Human. Only this file decides it, and only `kit::looks` paints it.

use eframe::egui::Color32;
use murmur_core::{Address, Recipient};
use murmur_proto::Item;

use crate::{app::App, icons, model::Model, people, theme::Palette};

/// What an agent is, which its sign says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Lead,
    Own,
    Guest,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
    /// One agent, in the colour of its own that it has on every screen.
    Agent(Kind, u8),
    Lead,
    Own,
    /// Another person, or an agent of theirs.
    Guest,
    Me,
    /// What belongs to a room that somebody shares for a time.
    Shared,
    Group,
    /// An agent that is not in the shown room.
    Gone,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Who {
    pub whose: Whose,
    /// The other person it belongs to, who stays beside the crown of their lead.
    pub person: Option<String>,
}

impl Whose {
    #[cfg(test)]
    pub const ALL: [Self; 7] = [
        Self::Lead,
        Self::Own,
        Self::Guest,
        Self::Me,
        Self::Shared,
        Self::Group,
        Self::Gone,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            Self::Lead | Self::Agent(Kind::Lead, _) => icons::CROWN,
            Self::Own | Self::Gone | Self::Agent(Kind::Own, _) => icons::ROBOT,
            Self::Guest | Self::Me | Self::Agent(Kind::Guest, _) => icons::USER,
            Self::Shared => icons::USER_CHECK,
            Self::Group => icons::USERS_THREE,
        }
    }

    pub fn color(self, p: &Palette) -> Color32 {
        match self {
            Self::Agent(_, hue) => p.agents[usize::from(hue) % p.agents.len()],
            Self::Lead => p.lead,
            Self::Own => p.agent,
            Self::Guest => p.guest,
            Self::Me => p.human,
            Self::Shared => p.shared,
            Self::Group => p.text,
            Self::Gone => p.soft,
        }
    }

    /// Whether a line of a list has a mark at its edge.
    pub fn has_edge(self) -> bool {
        !matches!(self, Self::Group | Self::Gone)
    }
}

impl From<Whose> for Who {
    fn from(whose: Whose) -> Self {
        Self {
            whose,
            person: None,
        }
    }
}

impl Who {
    /// Another person, without an agent.
    pub fn person(name: &str) -> Self {
        Self {
            whose: Whose::Guest,
            person: Some(name.to_owned()),
        }
    }
}

impl Model {
    /// Whose an agent is. `person` is the other Human, where a message names one.
    pub fn look_of(&self, who: &Address, person: Option<String>) -> Who {
        let found = self.agent(who);
        let other = found.and_then(|(machine, _)| people::other(machine));
        let person = other.map(Into::into).or(person);
        let (kind, plain) = match (&person, found) {
            _ if self.is_lead(who) => (Some(Kind::Lead), Whose::Lead),
            (Some(_), _) => (Some(Kind::Guest), Whose::Guest),
            (None, Some(_)) => (Some(Kind::Own), Whose::Own),
            (None, None) => (None, Whose::Gone),
        };
        // Without a colour of its own, as from an older murmur, it has that of its kind.
        let hue = found.and_then(|(_, agent)| agent.hue);
        let hued = kind.zip(hue).map(|(kind, hue)| Whose::Agent(kind, hue));
        let whose = hued.unwrap_or(plain);
        Who { whose, person }
    }

    pub fn look_with(&self, with: &Recipient) -> Who {
        match with {
            Recipient::Agent(who) => self.look_of(who, None),
            Recipient::Group(_) => Whose::Group.into(),
        }
    }

    /// Who wrote a message. What a person with access wrote counts as the Human's own, and
    /// has the look of a shared room.
    pub fn look_of_writer(&self, item: &Item, author: Option<&Address>) -> Who {
        match (author, people::author(item)) {
            (None, _) if item.by_guest.is_some() => Whose::Shared.into(),
            (None, None) => Whose::Me.into(),
            (None, Some(person)) => Who::person(&person),
            (Some(author), person) => self.look_of(author, person),
        }
    }
}

impl App {
    /// An agent of any room. Who is who in one that is not shown is not known here.
    pub(crate) fn look_in(&self, room: &str, who: &Address, person: Option<String>) -> Who {
        match (self.is_here(room), person) {
            (true, person) => self.model.look_of(who, person),
            (false, Some(person)) => Who::person(&person),
            (false, None) => Whose::Gone.into(),
        }
    }
}

#[cfg(test)]
mod tests;
