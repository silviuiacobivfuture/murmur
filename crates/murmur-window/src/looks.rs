//! Whose something is: of the lead, of an agent of this Human, of an agent of another
//! person, or of the Human. Only this file decides it, and only `kit::looks` paints it.

use eframe::egui::Color32;
use murmur_core::{Address, Recipient};
use murmur_proto::Item;

use crate::{app::App, icons, model::Model, people, theme::Palette};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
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
            Self::Lead => icons::CROWN,
            Self::Own | Self::Gone => icons::ROBOT,
            Self::Guest | Self::Me => icons::USER,
            Self::Shared => icons::USER_CHECK,
            Self::Group => icons::USERS_THREE,
        }
    }

    pub fn color(self, p: &Palette) -> Color32 {
        match self {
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
        let whose = match (&person, found) {
            _ if self.is_lead(who) => Whose::Lead,
            (Some(_), _) => Whose::Guest,
            (None, Some(_)) => Whose::Own,
            (None, None) => Whose::Gone,
        };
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
