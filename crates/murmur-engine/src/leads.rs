//! Who leads, from all that was ever said about it.
//!
//! Only murmur chooses. What it did counts if it names the root, which is where that began:
//! the lead that the room had when murmur took over, or nobody. So it does not matter in
//! which order entries arrive, and two sides of a split network agree as soon as they meet:
//! the latest one leads.
//!
//! Until 0.8 the Human chose, with `Event::Lead`, and the latest of those was the root. The
//! first `LeadStep::Kept` in the log ends that: it names the one that still counts. Any
//! other one has no effect, whoever wrote it, whatever its time is, and whenever it arrives.

mod notes;
mod place;
mod removed;

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{
    AgentRef, EntryId, Event, LEAD_BEGIN, LeadChange, LeadGone, LeadNotes, LeadStep,
    MAX_LEAD_NOTES, Packed, Refused,
};

use crate::{Engine, EngineError, members::Moment};

/// How murmur chose a lead.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Taken {
    after: EntryId,
    replaces: EntryId,
    /// `None`: it only has another name.
    why: Option<(LeadGone, bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) machine: MachineId,
    pub(crate) agent: Label,
    taken: Option<Taken>,
}

/// All choices of a lead.
#[derive(Debug, Default)]
pub(crate) struct Choices(
    BTreeMap<Moment, Choice>,
    removed::Removals,
    /// What `LeadStep::Kept` said.
    BTreeMap<Moment, Option<EntryId>>,
);

fn id_of((_, author, sequence): Moment) -> EntryId {
    EntryId { author, sequence }
}

impl Choices {
    pub(crate) fn add(&mut self, at: Moment, machine: MachineId, agent: &Label) {
        let choice = Choice {
            machine,
            agent: agent.clone(),
            taken: None,
        };
        self.0.insert(at, choice);
    }

    fn take(&mut self, at: Moment, agent: Label, taken: Taken) {
        let choice = Choice {
            machine: at.1,
            agent,
            taken: Some(taken),
        };
        self.0.insert(at, choice);
    }

    fn named(&self, id: EntryId) -> Option<(Moment, &Choice)> {
        let mut all = self.0.iter();
        let found = all.find(|(at, _)| id_of(**at) == id);
        found.map(|(at, choice)| (*at, choice))
    }

    /// A machine can give another name only to a lead of its own.
    fn is_sound(&self, choice: &Choice) -> bool {
        let Some(taken) = &choice.taken else {
            return true;
        };
        let before = || self.named(taken.replaces);
        taken.why.is_some() || before().is_some_and(|(_, one)| one.machine == choice.machine)
    }

    /// Who led right before `end`, or now.
    pub(crate) fn at(&self, end: Option<Moment>) -> Option<(Moment, &Choice)> {
        let known = || {
            let all = self.0.iter().rev();
            all.skip_while(move |(at, _)| end.is_some_and(|end| **at >= end))
        };
        let root = self.root_at(end);
        let id = root.map_or(LEAD_BEGIN, |(at, _)| id_of(at));
        let counts = |at: Moment, choice: &Choice| {
            choice.taken.as_ref().is_some_and(|one| one.after == id)
                && root.is_none_or(|(root, _)| at > root)
                && self.is_sound(choice)
        };
        let is_first = |choice: &Choice| {
            let taken = choice.taken.as_ref();
            taken.is_some_and(|one| one.replaces == LEAD_BEGIN)
        };
        let later = known().find(|(at, one)| counts(**at, one) && !is_first(one));
        // There is only one first lead. A machine that did not know of it yet, and chose
        // another one, must not replace whoever leads.
        let first = || {
            let all = known().filter(|(at, one)| counts(**at, one) && is_first(one));
            all.last()
        };
        let taken = later.or_else(first).map(|(at, choice)| (*at, choice));
        taken.or(root)
    }

    /// What ended the time in which the Human chose: the first one that can be true.
    fn kept(&self) -> Option<(Moment, Option<(Moment, &Choice)>)> {
        self.2.iter().find_map(|(at, choice)| match choice {
            None => Some((*at, None)),
            Some(id) => {
                let root = self.named(*id).filter(|(_, one)| one.taken.is_none());
                let root = root.filter(|(chosen, _)| chosen < at)?;
                Some((*at, Some(root)))
            }
        })
    }

    fn root_at(&self, end: Option<Moment>) -> Option<(Moment, &Choice)> {
        match self.kept() {
            Some((at, root)) if end.is_none_or(|end| end > at) => root,
            _ => {
                let all = self.0.iter().rev();
                let mut all = all.skip_while(|(at, _)| end.is_some_and(|end| **at >= end));
                let root = all.find(|(_, choice)| choice.taken.is_none());
                root.map(|(at, choice)| (*at, choice))
            }
        }
    }

    /// The latest one, whether it counts or not. What a lead does is signed later.
    pub(crate) fn last(&self) -> Option<Moment> {
        self.0.keys().next_back().copied()
    }

    /// Where the choices of murmur begin.
    fn root(&self) -> EntryId {
        self.root_at(None).map_or(LEAD_BEGIN, |(at, _)| id_of(at))
    }

    fn all(&self) -> impl Iterator<Item = (&Moment, &Choice)> {
        self.0.iter()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Leads {
    /// By the choice that they replace: who starts one, and when that arrived here.
    starts: BTreeMap<EntryId, BTreeMap<Moment, u64>>,
    /// Why a machine started one in place of that choice.
    places: place::Places,
    notes: BTreeMap<(MachineId, Label), (Moment, u64, String)>,
}

impl Leads {
    /// The body of older notes may go.
    pub(crate) fn is_needed(&self, id: EntryId) -> bool {
        self.notes.values().any(|(at, ..)| id_of(*at) == id)
    }
}

impl Engine {
    /// Notes an entry about the lead. Only what the owner's machines write counts, and
    /// only the owner's agents lead.
    pub(crate) fn learn_lead(&mut self, at: Moment, received: u64, event: &Event) {
        let author = at.1;
        match event {
            Event::Lead { machine, agent } => {
                self.note_unsure(*machine);
                if self.members.is_owners(author) && self.members.is_owners(*machine) {
                    self.board.people.choices.add(at, *machine, agent);
                }
            }
            Event::LeadStep(step) if self.members.is_owners(author) => match step.read() {
                Ok(LeadStep::Takes {
                    agent,
                    after,
                    replaces,
                    why,
                    started,
                }) => {
                    let why = Some((why, started));
                    let taken = Taken {
                        after,
                        replaces,
                        why,
                    };
                    self.board.people.choices.take(at, agent, taken);
                }
                Ok(LeadStep::Renamed {
                    agent,
                    after,
                    replaces,
                }) => {
                    let taken = Taken {
                        after,
                        replaces,
                        why: None,
                    };
                    self.board.people.choices.take(at, agent, taken);
                }
                Ok(LeadStep::Starts { replaces, .. }) => {
                    let starts = self.leads.starts.entry(replaces).or_default();
                    starts.insert(at, received);
                }
                Ok(LeadStep::Removed { replaces }) => {
                    self.board.people.choices.end(replaces, at, received);
                }
                Ok(LeadStep::Placed {
                    replaces,
                    why,
                    record,
                }) => self.leads.places.note(at, replaces, (why, record)),
                Ok(LeadStep::Kept { choice }) => {
                    self.board.people.choices.2.insert(at, choice);
                }
                Err(_) => {}
            },
            Event::LeadNotes(notes) if self.members.is_owners(author) => {
                let Ok(LeadNotes { agent, text }) = notes.read() else {
                    return;
                };
                let key = (author, agent);
                let known = self.leads.notes.get(&key).map(|(at, ..)| *at);
                if text.len() <= MAX_LEAD_NOTES && known < Some(at) {
                    self.leads
                        .notes
                        .insert(key, (at, at.0.millis.min(received), text));
                }
            }
            _ => {}
        }
        self.lead = self.board.people.choices.at(None).map(Into::into);
    }

    /// Why the present lead leads. `None` if nobody led before it, or if the Human chose it
    /// until 0.8.
    pub fn lead_change(&self) -> Option<LeadChange> {
        let choices = &self.board.people.choices;
        let (mut at, mut choice) = choices.at(None)?;
        let now = self.lead()?;
        // Its other name says nothing about why.
        for _ in 0..choices.0.len() {
            let taken = choice.taken.as_ref()?;
            let (before_at, before) = choices.named(taken.replaces)?;
            let Some((why, started)) = taken.why.clone() else {
                (at, choice) = (before_at, before);
                continue;
            };
            let why = match choices.has_ended(taken.replaces, at) {
                true => LeadGone::Removed,
                false => why,
            };
            let before = Address {
                agent: before.agent.clone(),
                machine: self.last_name(before.machine)?,
            };
            return Some(LeadChange::new(at.0.millis, &now, before, why, started));
        }
        None
    }

    /// Whether murmur started the Claude that leads, or that led once, for that.
    pub fn was_started_to_lead(&self, agent: &AgentRef) -> bool {
        let people = &self.board.people;
        people.choices.all().any(|(at, one)| {
            let started = one.taken.as_ref().and_then(|taken| taken.why.as_ref());
            started.is_some_and(|(_, started)| *started)
                && people.present(
                    &AgentRef {
                        machine: one.machine,
                        agent: one.agent.clone(),
                    },
                    *at,
                ) == *agent
        })
    }

    fn step(&mut self, step: &LeadStep, now: u64) -> Result<EntryId, EngineError> {
        // As later than all others, whatever the clock here says.
        let replaced = self.board.people.choices.last().map(|at| at.0);
        let step = Packed::new(step).map_err(|_| EngineError::Internal)?;
        self.record_over(replaced, Event::LeadStep(step), now)
    }

    /// Whether `keep_lead` has something to do.
    pub fn has_old_lead(&self) -> bool {
        let choices = &self.board.people.choices;
        let is_old = self.is_owners() && !self.has_router() && choices.kept().is_none();
        is_old && choices.root_at(None).is_some()
    }

    /// Whether the Human chose the lead of this room once, and murmur went on with that one.
    pub fn kept_old_lead(&self) -> bool {
        let kept = self.board.people.choices.kept();
        kept.is_some_and(|(_, root)| root.is_some())
    }

    /// From now on only murmur chooses here, and begins with the lead that the room has. If
    /// it has none, only a machine that `is_sure` may say so, since it knows all of the log.
    pub fn keep_lead(&mut self, is_sure: bool, now: u64) -> Result<(), EngineError> {
        let choices = &self.board.people.choices;
        // The router is no lead of a room.
        if !self.is_owners() || self.has_router() || choices.kept().is_some() {
            return Ok(());
        }
        let choice = choices.root_at(None).map(|(at, _)| id_of(at));
        if choice.is_some() || is_sure {
            self.step(&LeadStep::Kept { choice }, now)?;
        }
        Ok(())
    }

    /// An agent here leads because the one before cannot, or as the first one. `replaces` is
    /// the choice that whoever decided this looked at.
    pub fn take_lead(
        &mut self,
        claude_session: &str,
        replaces: EntryId,
        why: LeadGone,
        started: bool,
        now: u64,
    ) -> Result<Address, EngineError> {
        self.require_owner()?;
        let address = self.address(claude_session)?;
        let after = self.board.people.choices.root();
        if self.to_follow() != replaces {
            return Err(Refused::ChangeOutdated.into());
        }
        let step = LeadStep::Takes {
            agent: address.agent.clone(),
            after,
            replaces,
            why,
            started,
        };
        self.transact(now, |engine| {
            engine.keep_lead(false, now)?;
            engine.step(&step, now)?;
            engine.free_lead_names(now)?;
            engine.address(claude_session)
        })
    }

    /// The lead here has another name.
    pub(crate) fn rename_lead(&mut self, agent: Label, now: u64) -> Result<(), EngineError> {
        let replaces = self.to_follow();
        let after = self.board.people.choices.root();
        let step = LeadStep::Renamed {
            agent,
            after,
            replaces,
        };
        self.transact(now, |engine| {
            engine.keep_lead(false, now)?;
            engine.step(&step, now)?;
            engine.free_lead_names(now)
        })
    }
}
