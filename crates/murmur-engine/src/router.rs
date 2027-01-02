//! The router: the agent that leads the group of the Human's machines. So who it is, and
//! who follows when it is gone, is the same as for the lead of a room, see `leads`. What is
//! here is only whether the Human wants one, whether one is needed now, and what it did.
//!
//! A Claude costs something. So none starts before the Human wrote something for it.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Address, Label, Recipient, Timestamp};
use murmur_proto::{
    Attachment, EntryId, Event, Handed, Item, Message, Packed, Quick, READS, ROUTER, RouterSet,
    RouterStep, Sender, Sent,
};

use crate::{Draft, Engine, EngineError, members::Moment};

/// How many messages are looked at to find those that wait.
const LOOK_BACK: usize = 20;

#[derive(Debug, Default)]
pub(crate) struct Router {
    set: Option<(Moment, bool)>,
    /// When the Human last wrote while none ran.
    needed: Option<Moment>,
    /// What the Human wrote to it.
    said: BTreeMap<Moment, EntryId>,
    /// What of that was answered, handed on or taken back.
    done: BTreeSet<EntryId>,
    handed: BTreeMap<EntryId, Vec<Handed>>,
}

fn id_of((_, author, sequence): Moment) -> EntryId {
    EntryId { author, sequence }
}

impl Router {
    fn on_since(&self) -> Option<Moment> {
        self.set.filter(|(_, on)| *on).map(|(at, _)| at)
    }

    /// The oldest first. An answer is to all that came before it.
    fn waiting(&self) -> Vec<EntryId> {
        let Some(since) = self.on_since() else {
            return Vec::new();
        };
        let said = self.said.range(since..).rev().take(LOOK_BACK);
        let open = said.take_while(|(_, id)| !self.done.contains(id));
        let mut open: Vec<_> = open.map(|(_, id)| *id).collect();
        open.reverse();
        open
    }
}

impl Engine {
    /// Notes what an entry says about the router. In a room nothing ever does.
    pub(crate) fn learn_router(&mut self, at: Moment, event: &Event) {
        let id = id_of(at);
        match event {
            Event::Message(message) if message.from == Sender::User => {
                self.router.said.insert(at, id);
            }
            Event::Answer(answer) => {
                self.router.done.insert(answer.to);
            }
            Event::TakenBack { message } => {
                self.router.done.insert(*message);
            }
            Event::RouterSet(set) if self.is_own_word(id.author) => {
                let Ok(set) = set.read() else { return };
                if self.router.set.is_none_or(|(known, _)| known < at) {
                    self.router.set = Some((at, set.on));
                }
                self.agents.routes = true;
            }
            Event::Routed(step) if self.is_own_word(id.author) => match step.read() {
                Ok(RouterStep::Needed) => {
                    self.router.needed = self.router.needed.max(Some(at));
                }
                Ok(RouterStep::Handed(handed)) => {
                    self.router.done.insert(handed.message);
                    let all = self.router.handed.entry(handed.message).or_default();
                    all.push(handed);
                }
                Ok(RouterStep::Quick(_)) | Err(_) => {}
            },
            _ => {}
        }
    }

    /// Whether the Human ever turned it on or off, which happens only in the group.
    pub fn has_router(&self) -> bool {
        self.router.set.is_some()
    }

    pub fn is_router_on(&self) -> bool {
        self.router.on_since().is_some()
    }

    /// Whether one may start now: the Human wrote something, and nobody did anything
    /// about it yet.
    pub fn is_router_needed(&self) -> bool {
        if !self.is_router_on() {
            return false;
        }
        let present = self.board.people.choices.at(None).map(|(at, _)| at);
        self.router.needed > present || !self.router.waiting().is_empty()
    }

    /// Turns it on or off. On again begins anew, so one that could not start can.
    pub fn turn_router(&mut self, on: bool, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        let name: Label = ROUTER.parse().map_err(|_| EngineError::Internal)?;
        let before = self.router.set.map(|(at, _)| at.0);
        let set = Packed::new(&RouterSet { on }).map_err(|_| EngineError::Internal)?;
        let machine = self.id();
        self.transact(now, |engine| {
            engine.record_over(before, Event::RouterSet(set), now)?;
            // A place for one that starts later. Until then it is a lead that left.
            match on {
                true => {
                    let agent = name;
                    // Later than any that was there. Only in the log of the machines does this
                    // entry count: it is no room, and nobody leads there.
                    let place = Event::Lead { machine, agent };
                    let replaced = engine.board.people.choices.last().map(|at| at.0);
                    engine.record_over(replaced, place, now).map(|_| ())
                }
                false => Ok(()),
            }
        })
    }

    fn step_router(&mut self, step: &RouterStep, now: u64) -> Result<(), EngineError> {
        let step = Packed::new(step).map_err(|_| EngineError::Internal)?;
        self.record(Event::Routed(step), now)?;
        Ok(())
    }

    /// The Human wrote and none ran. Once is enough.
    pub fn need_router(&mut self, now: u64) -> Result<(), EngineError> {
        if !self.is_router_on() || self.is_router_needed() {
            return Ok(());
        }
        let Some(lead) = self.last_lead() else {
            return Ok(());
        };
        let step = Packed::new(&RouterStep::Needed).map_err(|_| EngineError::Internal)?;
        let after = Timestamp {
            millis: lead.at,
            counter: 0,
        };
        self.record_over(Some(after), Event::Routed(step), now)?;
        Ok(())
    }

    pub fn note_handed(&mut self, handed: Handed, now: u64) -> Result<(), EngineError> {
        self.step_router(&RouterStep::Handed(handed), now)
    }

    /// The chat of the router has all that the Human wrote without an address.
    pub fn note_quick(&mut self, quick: Quick, now: u64) -> Result<(), EngineError> {
        self.step_router(&RouterStep::Quick(quick), now)
    }

    /// What the router answered or asked back and the Human did not read. That it handed
    /// a message on is no news: the agent that has it answers.
    pub fn unread_of_router(&self, now: u64) -> Vec<Item> {
        if !self.is_router_on() {
            return Vec::new();
        }
        let mut unread = self.unread_answers(now);
        unread.retain(|item| match &item.event {
            Event::Answer(answer) => self.handed(answer.to).is_empty(),
            _ => false,
        });
        unread
    }

    /// Where this message went, the first one first.
    pub fn handed(&self, message: EntryId) -> &[Handed] {
        self.router.handed.get(&message).map_or(&[], Vec::as_slice)
    }

    /// What the Human wrote to the router and nobody did anything about yet, the oldest
    /// first.
    pub fn waits_for_router(&self) -> Vec<(EntryId, String)> {
        let waiting = self.router.waiting().into_iter();
        let all = waiting.filter_map(|id| Some((id, self.said_to_router(id)?.text)));
        all.collect()
    }

    /// The Human's own words to the router. Nothing else that an entry could hold, or an
    /// agent could make another agent do something in their name.
    pub fn said_to_router(&self, id: EntryId) -> Option<Message> {
        let item = self.entry(id).ok()??;
        let is_own = self.is_same_human(id.author) && !item.taken_back;
        match item.event {
            Event::Message(message) if is_own && message.from == Sender::User => Some(message),
            _ => None,
        }
    }

    /// What the Human and the router wrote, where messages went, and who took over.
    pub fn router_chat(
        &self,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<Item>, EngineError> {
        let is_shown = |item: &Item| match &item.event {
            Event::Message(_) | Event::Answer(_) => item.event.is_known_to(READS),
            Event::Routed(step) => {
                matches!(
                    step.read(),
                    Ok(RouterStep::Handed(_) | RouterStep::Quick(_))
                )
            }
            _ => false,
        };
        self.history_of(before, limit, |_| true, is_shown)
    }

    /// Brings a message of the Human to an agent of theirs in this room. `note` is what the
    /// router says, and never looks like a part of the message.
    pub fn hand_on(
        &mut self,
        to: &Address,
        (text, attachments): (String, Vec<Attachment>),
        note: &str,
        now: u64,
    ) -> Result<Sent, EngineError> {
        let machine = self.require_machine(&to.machine)?;
        self.require_same_human(machine)?;
        let draft = Draft {
            text,
            attachments,
            why: note.to_owned(),
            ..Draft::default()
        };
        let to = Recipient::Agent(to.clone());
        let sent = self.send(Sender::User, &to, draft, now)?;
        sent.into_iter().next().ok_or(EngineError::Internal)
    }
}
