//! The history of one agent, for the view that shows only that.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Address, Label, MachineId, Timestamp};
use murmur_proto::{AgentRef, EntryId, Event, Item, READS, Sender};
use murmur_store::Shown;

use crate::{Engine, EngineError, index::LOOKED_UP};

/// Who takes part in an entry.
#[derive(Debug)]
enum Talk {
    /// An agent, and the other one if there is one. The Human is not named.
    Agents(u32, Option<u32>),
    /// The same as in another entry, which can arrive later.
    About(EntryId),
}

#[derive(Debug)]
struct Noted {
    talk: Talk,
    /// The time it is signed with. `None` if only the entry itself says that.
    signed: Option<Timestamp>,
}

/// By entry and by agent, so that the many others need not be looked at. Derived from
/// the log, for entries that still have a body.
#[derive(Debug, Default)]
pub(crate) struct Talks {
    noted: BTreeMap<EntryId, Noted>,
    /// Agents by the name that they had in an entry. The number is a place in `of`.
    agents: BTreeMap<(MachineId, Label), u32>,
    of: Vec<BTreeSet<EntryId>>,
    /// Entries about another one, by that.
    about: BTreeMap<EntryId, BTreeSet<EntryId>>,
}

impl Talks {
    /// `signed`: see `Noted`.
    pub(crate) fn learn(&mut self, id: EntryId, signed: Option<Timestamp>, event: &Event) {
        let mut here = |name: &Label| self.number(id.author, name);
        let talk = match event {
            Event::Message(message) | Event::ToSubagent { message, .. } => {
                let from = match &message.from {
                    Sender::User => None,
                    Sender::Agent(name) => Some(here(name)),
                };
                Talk::Agents(self.number(message.machine, &message.to.agent), from)
            }
            Event::Answer(answer) => Talk::Agents(here(&answer.from), None),
            Event::Question(question) => Talk::Agents(here(&question.from), None),
            Event::Dialog(dialog) => Talk::Agents(here(&dialog.from), None),
            Event::DialogAnswer { dialog, .. } | Event::DialogClosed { dialog, .. } => {
                Talk::About(*dialog)
            }
            _ => return,
        };
        self.forget(id);
        match &talk {
            Talk::Agents(one, other) => {
                for number in [Some(*one), *other].into_iter().flatten() {
                    if let Some(all) = self.of.get_mut(number as usize) {
                        all.insert(id);
                    }
                }
            }
            Talk::About(other) => _ = self.about.entry(*other).or_default().insert(id),
        }
        self.noted.insert(id, Noted { talk, signed });
    }

    fn number(&mut self, machine: MachineId, name: &Label) -> u32 {
        let next = self.of.len() as u32;
        let number = *self.agents.entry((machine, name.clone())).or_insert(next);
        if number == next {
            self.of.push(BTreeSet::new());
        }
        number
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        let Some(gone) = self.noted.remove(&id) else {
            return;
        };
        match gone.talk {
            Talk::Agents(one, other) => {
                for number in [Some(one), other].into_iter().flatten() {
                    if let Some(all) = self.of.get_mut(number as usize) {
                        all.remove(&id);
                    }
                }
            }
            Talk::About(other) => {
                if let Some(all) = self.about.get_mut(&other) {
                    all.remove(&id);
                    if all.is_empty() {
                        self.about.remove(&other);
                    }
                }
            }
        }
    }

    /// The numbers of an agent that had these names.
    fn numbers(&self, machine: MachineId, names: &[Label]) -> Vec<u32> {
        let known = names.iter().cloned();
        let known = known.filter_map(|name| self.agents.get(&(machine, name)));
        known.copied().collect()
    }

    fn is_with(&self, id: EntryId, numbers: &[u32]) -> bool {
        let talk = match self.noted.get(&id).map(|noted| &noted.talk) {
            Some(Talk::About(other)) => self.noted.get(other).map(|noted| &noted.talk),
            talk => talk,
        };
        match talk {
            Some(Talk::Agents(one, other)) => {
                numbers.contains(one) || other.is_some_and(|other| numbers.contains(&other))
            }
            Some(Talk::About(_)) | None => false,
        }
    }

    /// All entries for which `is_with` holds, or `None` if they are more than `most`.
    fn all_with(&self, numbers: &[u32], most: usize) -> Option<BTreeSet<EntryId>> {
        let of = || numbers.iter().filter_map(|one| self.of.get(*one as usize));
        if of().map(BTreeSet::len).sum::<usize>() > most {
            return None;
        }
        let mut all: BTreeSet<_> = of().flatten().copied().collect();
        let about = all.iter().filter_map(|id| self.about.get(id)).flatten();
        let about: Vec<_> = about.copied().collect();
        all.extend(about);
        Some(all)
    }

    fn signed(&self, id: EntryId) -> Option<Timestamp> {
        self.noted.get(&id)?.signed
    }
}

impl Engine {
    /// What this agent and the Human or other agents said to each other, newest
    /// first: messages, answers, questions, and dialogs with how they ended.
    /// Pages as in `history`. An agent here is also found under its former
    /// names. Of one elsewhere with murmur 0.3 only the name it had in each entry is
    /// known.
    pub fn history_with(
        &self,
        agent: &Address,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<Item>, EngineError> {
        self.history_for(READS, Some(agent), before, limit)
    }

    /// As `history`, or `history_with` an agent, without what a client cannot
    /// read, see `Event::is_known_to`.
    pub fn history_for(
        &self,
        reads: u16,
        with: Option<&Address>,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<Item>, EngineError> {
        let is_readable = |item: &Item| item.event.is_known_to(reads);
        let Some(agent) = with else {
            return self.history_of(before, limit, |_| true, is_readable);
        };
        let machine = self.require_machine(&agent.machine)?;
        let session = (machine == self.id())
            .then(|| self.agents.session_of(&agent.agent))
            .flatten();
        let names = match session {
            Some(session) => self.agents.names(&session),
            // Nobody has to be there any more to be read about.
            None => {
                let known = self.agents_on(machine);
                let of_others = |name: &Label| known.iter().any(|info| info.name == *name);
                let mut names = self.room_state().former_names(&AgentRef {
                    machine,
                    agent: agent.agent.clone(),
                });
                names.retain(|name| !of_others(name));
                names.push(agent.agent.clone());
                names
            }
        };
        let numbers = self.talks.numbers(machine, &names);
        let Some(all) = self.talks.all_with(&numbers, LOOKED_UP) else {
            let is_with = |id| self.talks.is_with(id, &numbers);
            return self.history_of(before, limit, is_with, is_readable);
        };
        let signed = |id: EntryId| (id.author, id.sequence, self.talks.signed(id));
        let mut places = self.store.places(all.into_iter().map(signed))?;
        places.retain(|(at, ..)| before.is_none_or(|before| *at < before));
        let mut left = places.as_slice();
        self.pages(before, limit, is_readable, |_, wanted| {
            loop {
                let (page, rest) = left.split_at(wanted.min(left.len()));
                left = rest;
                let shown = self.store.shown_at(page)?;
                if !shown.is_empty() || page.is_empty() {
                    return Ok(shown);
                }
            }
        })
    }

    /// A page of the entries that `accept` wants, if they can be shown.
    pub(crate) fn history_of(
        &self,
        before: Option<Timestamp>,
        limit: usize,
        accept: impl Fn(EntryId) -> bool,
        is_readable: impl Fn(&Item) -> bool,
    ) -> Result<Vec<Item>, EngineError> {
        let accept = |author, sequence| accept(EntryId { author, sequence });
        self.pages(before, limit, is_readable, |before, wanted| {
            Ok(self.store.timeline_of(before, wanted, accept)?)
        })
    }

    /// Fills a page with what can be shown of what `next` reads: so many entries before
    /// a time, and nothing only at the end.
    fn pages(
        &self,
        mut before: Option<Timestamp>,
        limit: usize,
        is_readable: impl Fn(&Item) -> bool,
        mut next: impl FnMut(Option<Timestamp>, usize) -> Result<Vec<Shown>, EngineError>,
    ) -> Result<Vec<Item>, EngineError> {
        let mut items = Vec::new();
        // Entries that cannot be shown must not make a page look like the last.
        while items.len() < limit {
            let page = next(before, limit - items.len())?;
            let Some(last) = page.last() else {
                break;
            };
            before = Some(last.at);
            let shown = page.iter().filter_map(|shown| self.item(shown));
            items.extend(shown.filter(&is_readable));
        }
        Ok(items)
    }
}
