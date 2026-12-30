//! Names an agent together with its machine. Two of them can have the same name
//! or title, so the machine is never left out and is cut last.

use murmur_core::{Address, Recipient};

use crate::{app::App, herdr::states::Agent, model::Model, text::one_line};

/// How long a title may be inside a sentence, so that the machine still fits.
const IN_WORDS: usize = 24;

/// Where an agent is, to be written beside its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The name of the agent, where the machine alone is not enough.
    pub agent: Option<String>,
    pub machine: String,
    pub is_this: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub title: String,
    /// `None` if there is only one machine, which says nothing new.
    pub place: Option<Place>,
}

impl Place {
    pub fn words(&self) -> String {
        match &self.agent {
            Some(agent) => format!("{agent}@{}", self.machine),
            None => self.machine.clone(),
        }
    }

    /// With at most so many letters. The name is cut before the machine.
    pub fn within(&self, letters: usize) -> String {
        let Some(agent) = &self.agent else {
            return fitted(&self.machine, letters);
        };
        let left = letters.saturating_sub(self.machine.chars().count() + 1);
        match agent.chars().count() <= left {
            true => self.words(),
            false if left < 2 => fitted(&format!("@{}", self.machine), letters),
            false => format!("{}@{}", fitted(agent, left), self.machine),
        }
    }
}

/// Cut to so many letters, with the sign for what is missing among them.
fn fitted(text: &str, letters: usize) -> String {
    match text.chars().count() <= letters {
        true => text.to_owned(),
        false => one_line(text, letters.saturating_sub(1)),
    }
}

impl Named {
    /// Whether the address is all there is to say.
    pub fn is_address(&self) -> bool {
        let agent = self.place.as_ref().and_then(|place| place.agent.as_ref());
        agent == Some(&self.title)
    }

    /// Inside a sentence, such as "Docs on laptop".
    pub fn words(&self) -> String {
        self.with_title(one_line(&self.title, IN_WORDS))
    }

    /// The same with at most so many letters. The title is cut first.
    pub fn within(&self, letters: usize) -> String {
        let words = self.words();
        match (&self.place, words.chars().count() <= letters) {
            (_, true) => words,
            (Some(place), false) if self.is_address() => place.within(letters),
            (Some(place), false) => {
                let rest = self.with_title(String::new()).chars().count();
                match letters.saturating_sub(rest) {
                    0..2 => place.within(letters),
                    left => self.with_title(fitted(&self.title, left)),
                }
            }
            (None, false) => fitted(&self.title, letters),
        }
    }

    fn with_title(&self, title: String) -> String {
        match &self.place {
            None => title,
            Some(place) if self.is_address() => place.words(),
            Some(place) if place.agent.is_some() => format!("{title} ({})", place.words()),
            Some(place) => format!("{title} on {}", place.machine),
        }
    }
}

impl Model {
    /// The title and the machine of an agent.
    pub fn named(&self, who: &Address) -> Named {
        self.named_with(who, false)
    }

    /// The same with the name also where it is not the title, for lists to choose
    /// from and for what the Human decides.
    pub fn named_fully(&self, who: &Address) -> Named {
        self.named_with(who, true)
    }

    fn named_with(&self, who: &Address, fully: bool) -> Named {
        let title = self.title(who);
        let machines = self.status.iter().flat_map(|status| &status.machines);
        let (mut count, mut is_twin, mut is_this) = (0, false, false);
        for machine in machines {
            count += 1;
            match machine.name == who.machine {
                true => is_this |= machine.is_this,
                false => is_twin |= machine.agents.iter().any(|agent| agent.name == who.agent),
            }
        }
        let is_whole = is_twin || (fully && title != who.agent.as_str());
        let place = Place {
            agent: is_whole.then(|| who.agent.to_string()),
            machine: who.machine.to_string(),
            is_this,
        };
        Named {
            title,
            place: (count > 1 || is_whole).then_some(place),
        }
    }

    /// An agent inside a sentence.
    pub fn words(&self, who: &Address) -> String {
        self.named(who).words()
    }

    pub fn words_of(&self, with: &Recipient) -> String {
        match with {
            Recipient::Agent(who) => self.words(who),
            Recipient::Group(_) => with.to_string(),
        }
    }
}

impl App {
    /// An agent of any room. Those of other rooms are known by name only.
    pub(crate) fn named_in(&self, room: &str, who: &Address) -> Named {
        match self.is_here(room) {
            true => self.model.named(who),
            false => Named {
                title: who.agent.to_string(),
                place: Some(Place {
                    agent: None,
                    machine: who.machine.to_string(),
                    is_this: false,
                }),
            },
        }
    }

    /// The same for an agent of the layout herdr, which knows the titles of
    /// every room.
    pub(crate) fn named_there(&self, agent: &Agent, fully: bool) -> Named {
        if agent.room == self.space_id() {
            return match fully {
                true => self.model.named_fully(&agent.who),
                false => self.model.named(&agent.who),
            };
        }
        let is_whole = fully && agent.title != agent.who.agent.as_str();
        Named {
            title: agent.title.clone(),
            place: Some(Place {
                agent: is_whole.then(|| agent.who.agent.to_string()),
                machine: agent.who.machine.to_string(),
                is_this: false,
            }),
        }
    }

    pub(crate) fn words_in(&self, room: &str, who: &Address) -> String {
        self.named_in(room, who).words()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(title: &str, agent: Option<&str>) -> Named {
        Named {
            title: title.into(),
            place: Some(Place {
                agent: agent.map(Into::into),
                machine: "build-box".into(),
                is_this: false,
            }),
        }
    }

    #[test]
    fn a_sentence_has_the_machine_and_a_name_only_once() {
        assert_eq!(named("Docs", None).words(), "Docs on build-box");
        assert_eq!(named("Docs", Some("docs")).words(), "Docs (docs@build-box)");
        assert_eq!(named("docs", Some("docs")).words(), "docs@build-box");
        let long = named(&"word ".repeat(40), None);
        assert!(long.words().ends_with("… on build-box"));
        assert_eq!(long.within(20), "word w… on build-box");
        assert_eq!(long.within(12), "build-box");
    }

    #[test]
    fn the_name_is_cut_before_the_machine() {
        let place = named("", Some("release-notes")).place.unwrap();
        assert_eq!(place.within(40), "release-notes@build-box");
        assert_eq!(place.within(16), "relea…@build-box");
        assert_eq!(place.within(10), "@build-box");
        assert_eq!(place.within(6), "@buil…");
    }
}
