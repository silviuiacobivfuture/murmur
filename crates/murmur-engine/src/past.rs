//! What was decided and changed in the room, by whom and where. From the log, so that
//! all machines say the same.

mod bounds;
mod say;
mod tasks;
mod words;

use std::collections::BTreeMap;

use murmur_core::{Address, Timestamp};
use murmur_proto::{AgentRef, Author, EntryId, Event, PastBy, PastKind, PastLine, Sender};
use murmur_store::Shown;

use self::say::Said;
use crate::{Engine, EngineError, find::LOOKED_AT, log::id_of, versions::read_event};

/// The key and the title of the task that each act was about, for those that counted.
type Named = BTreeMap<EntryId, (String, String)>;

impl Engine {
    /// Newest first, with where to go on if there is more.
    pub fn past(
        &self,
        kind: Option<PastKind>,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<(Vec<PastLine>, Option<Timestamp>), EngineError> {
        const PAGE: usize = 200;
        let tasks = self.board.named_acts();
        let mut lines = Vec::new();
        let mut next = before;
        for _ in 0..LOOKED_AT / PAGE {
            let page = self.store.timeline_of(next, PAGE, |_, _| true)?;
            for shown in &page {
                next = Some(shown.at);
                let line = self.past_line(shown, &tasks);
                lines.extend(line.filter(|line| kind.is_none_or(|kind| line.kind == kind)));
                if lines.len() >= limit {
                    return Ok((lines, next));
                }
            }
            if page.len() < PAGE {
                return Ok((lines, None));
            }
        }
        Ok((lines, next))
    }

    fn past_line(&self, shown: &Shown, tasks: &Named) -> Option<PastLine> {
        let id = id_of(&shown.entry);
        if !self.members.counts(id) {
            return None;
        }
        let event = read_event(&shown.entry.body)?;
        if self.is_held(id, &event) {
            return None;
        }
        let machine = self.members.name(id.author)?;
        let (by, task) = match &event {
            Event::Task(entry) => {
                let entry = entry.read().ok()?;
                let by = if entry.murmur {
                    None
                } else {
                    Some(entry.by.clone())
                };
                // What did not count never happened.
                (by, Some((entry, tasks.get(&id)?)))
            }
            Event::RoomSet { by, .. } | Event::ChangeAsked { by, .. } => (Some(by.clone()), None),
            _ => (Some(Author::Human), None),
        };
        let Said { kind, what, note } = match &task {
            Some((entry, (_, title))) => self.said_of_task(entry, title)?,
            None => self.said(&event)?,
        };
        let is_human = !matches!(by, None | Some(Author::Agent(_)));
        let other = self.is_foreign(id.author).then(|| {
            let name = self.human_name(self.human_of(id.author));
            name.map_or("Another Human".to_owned(), |name| name.to_string())
        });
        // What a guest did is not the Human's own word.
        let other = other.or_else(|| self.guest_author(id));
        Some(PastLine {
            id,
            at: shown.at,
            kind: match kind {
                // A yes or a no is a decision only if a person said it.
                PastKind::Decision if !is_human && task.is_some() => PastKind::Task,
                kind => kind,
            },
            unproven: by == Some(Author::Somebody),
            by: match (by, other) {
                (None, _) => PastBy::Murmur,
                (Some(Author::Agent(agent)), _) => PastBy::Agent {
                    agent: Address {
                        agent,
                        machine: machine.clone(),
                    },
                },
                (Some(_), Some(name)) => PastBy::Other { name },
                (Some(_), None) => PastBy::You,
            },
            machine,
            what,
            note,
            task: task.map(|(_, (key, _))| key.clone()),
        })
    }

    /// The entry that an answer is about, as far as it is still there.
    fn asked_before(&self, id: EntryId) -> Option<Event> {
        let stored = self.store.shown(id.author, id.sequence).ok()??;
        read_event(&stored.entry.body)
    }

    /// An agent as it is called now, or was.
    fn past_agent(&self, agent: &AgentRef) -> String {
        match self.members.name(agent.machine) {
            Some(machine) => format!("{}@{machine}", agent.agent),
            None => agent.agent.to_string(),
        }
    }

    fn past_sender(&self, id: EntryId, from: &Sender) -> String {
        match from {
            Sender::User => "the Human".into(),
            Sender::Agent(agent) => self.past_agent(&AgentRef {
                machine: id.author,
                agent: agent.clone(),
            }),
        }
    }
}
