//! The history of one agent, for the view that shows only that.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId, Timestamp};
use murmur_proto::{EntryId, Event, Item, Sender};

use crate::{Engine, EngineError};

/// Who takes part in an entry.
#[derive(Debug)]
enum Talk {
    /// An agent, by the name it had then, and the other one if there is one.
    /// The Human is not named.
    Agents((MachineId, Label), Option<(MachineId, Label)>),
    /// The same as in another entry, which can arrive later.
    About(EntryId),
}

/// By entry, so that the many others need not be read from the disk. Derived
/// from the log, for entries that still have a body.
#[derive(Debug, Default)]
pub(crate) struct Talks(BTreeMap<EntryId, Talk>);

impl Talks {
    pub(crate) fn learn(&mut self, id: EntryId, event: &Event) {
        let here = |name: &Label| (id.author, name.clone());
        let talk = match event {
            Event::Message(message) => {
                let to = (message.machine, message.to.agent.clone());
                let from = match &message.from {
                    Sender::User => None,
                    Sender::Agent(name) => Some(here(name)),
                };
                Talk::Agents(to, from)
            }
            Event::Answer(answer) => Talk::Agents(here(&answer.from), None),
            Event::Question(question) => Talk::Agents(here(&question.from), None),
            Event::Dialog(dialog) => Talk::Agents(here(&dialog.from), None),
            Event::DialogAnswer { dialog, .. } | Event::DialogClosed { dialog, .. } => {
                Talk::About(*dialog)
            }
            _ => return,
        };
        self.0.insert(id, talk);
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.0.remove(&id);
    }

    fn is_with(&self, id: EntryId, machine: MachineId, names: &[Label]) -> bool {
        let is_meant = |(on, name): &(MachineId, Label)| *on == machine && names.contains(name);
        let talk = match self.0.get(&id) {
            Some(Talk::About(other)) => self.0.get(other),
            talk => talk,
        };
        match talk {
            Some(Talk::Agents(one, other)) => is_meant(one) || other.as_ref().is_some_and(is_meant),
            Some(Talk::About(_)) | None => false,
        }
    }
}

impl Engine {
    /// What this agent and the Human or other agents said to each other, newest
    /// first: messages, answers, questions, and dialogs with how they ended.
    /// Pages as in `history`. An agent here is also found under its former
    /// names. Of one elsewhere only the name it had in each entry is known.
    pub fn history_with(
        &self,
        agent: &Address,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<Item>, EngineError> {
        let machine = self.require_machine(&agent.machine)?;
        let session = (machine == self.id())
            .then(|| self.agents.session_of(&agent.agent))
            .flatten();
        let names = match session {
            Some(session) => self.agents.names(&session),
            // Nobody has to be there any more to be read about.
            None => vec![agent.agent.clone()],
        };
        self.history_of(before, limit, |id| self.talks.is_with(id, machine, &names))
    }

    /// A page of the entries that `accept` wants.
    pub(crate) fn history_of(
        &self,
        mut before: Option<Timestamp>,
        limit: usize,
        accept: impl Fn(EntryId) -> bool,
    ) -> Result<Vec<Item>, EngineError> {
        let accept = |author, sequence| accept(EntryId { author, sequence });
        let mut items = Vec::new();
        // Entries that cannot be shown must not make a page look like the last.
        while items.len() < limit {
            let left = limit - items.len();
            let page = self.store.timeline_of(before, left, accept)?;
            let Some(last) = page.last() else {
                break;
            };
            before = Some(last.at);
            items.extend(page.iter().filter_map(|shown| self.item(shown)));
        }
        Ok(items)
    }
}
