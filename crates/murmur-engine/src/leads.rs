//! Who leads, from all that was ever said about it.
//!
//! The Human's latest choice is the root. What murmur did by itself since, because the lead
//! was gone, counts only if it names that root. So it does not matter in which order
//! entries arrive, and two sides of a split network agree as soon as they meet: the Human's
//! word wins, and among what murmur did the latest.

mod removed;

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{
    AgentRef, EntryId, Event, Held, LeadChange, LeadGone, LeadNotes, LeadStep, MAX_LEAD_NOTES,
    Packed, Refused, ShownNotes,
};

use crate::{Engine, EngineError, members::Moment};

/// How a lead came to be one without the Human's choice.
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
pub(crate) struct Choices(BTreeMap<Moment, Choice>, removed::Removals);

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
        let (root, chosen) = known().find(|(_, choice)| choice.taken.is_none())?;
        let id = id_of(*root);
        let mut later = known().take_while(|(at, _)| *at > root);
        let taken = later.find(|(_, choice)| {
            choice.taken.as_ref().is_some_and(|one| one.after == id) && self.is_sound(choice)
        });
        let (at, choice) = taken.unwrap_or((root, chosen));
        Some((*at, choice))
    }

    /// The latest one, whether it counts or not. What a lead does is signed later.
    pub(crate) fn last(&self) -> Option<Moment> {
        self.0.keys().next_back().copied()
    }

    /// The Human's choice behind the present lead.
    fn root(&self) -> Option<EntryId> {
        let mut all = self.0.iter().rev();
        let root = all.find(|(_, choice)| choice.taken.is_none());
        root.map(|(at, _)| id_of(*at))
    }

    fn all(&self) -> impl Iterator<Item = (&Moment, &Choice)> {
        self.0.iter()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Leads {
    /// By the choice that they replace: who starts one, and when that arrived here.
    starts: BTreeMap<EntryId, BTreeMap<Moment, u64>>,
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

    /// Why the present lead leads. `None` if the Human chose it.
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
        let replaced = self.board.people.choices.last().map(|at| at.0);
        let step = Packed::new(step).map_err(|_| EngineError::Internal)?;
        self.record_over(replaced, Event::LeadStep(step), now)
    }

    /// An agent here leads because the one before cannot. `replaces` is the choice that
    /// whoever decided this looked at.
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
        let choices = &self.board.people.choices;
        let after = choices.root().ok_or(EngineError::Internal)?;
        if self.last_lead().map(|lead| lead.chosen) != Some(replaces) {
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
            engine.step(&step, now)?;
            engine.free_lead_names(now)?;
            engine.address(claude_session)
        })
    }

    /// The lead here has another name.
    pub(crate) fn rename_lead(&mut self, agent: Label, now: u64) -> Result<(), EngineError> {
        let replaces = self.last_lead().map(|lead| lead.chosen);
        let both = self.board.people.choices.root().zip(replaces);
        let (after, replaces) = both.ok_or(EngineError::Internal)?;
        let step = LeadStep::Renamed {
            agent,
            after,
            replaces,
        };
        self.transact(now, |engine| {
            engine.step(&step, now)?;
            engine.free_lead_names(now)
        })
    }

    /// Says that this machine starts a Claude in place of the present lead.
    pub fn claim_lead_start(&mut self, why: LeadGone, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        let Some(lead) = self.last_lead() else {
            return Ok(());
        };
        let step = LeadStep::Starts {
            replaces: lead.chosen,
            why,
        };
        self.step(&step, now)?;
        Ok(())
    }

    /// Which machines said that they start one in place of the present lead, the first one
    /// first, and when that arrived here.
    pub fn lead_starts(&self) -> Vec<(MachineId, u64)> {
        let present = self.last_lead().map(|lead| lead.chosen);
        let starts = present.and_then(|chosen| self.leads.starts.get(&chosen));
        let starts = starts.into_iter().flatten();
        let mut all: Vec<(MachineId, u64)> = Vec::new();
        for (at, received) in starts {
            if self.is_own_member(at.1) && !all.iter().any(|(one, _)| *one == at.1) {
                all.push((at.1, *received));
            }
        }
        all
    }

    /// How many leads murmur started for this room since then, by the clock of this machine.
    pub fn lead_starts_since(&self, since: u64) -> usize {
        let all = self.leads.starts.values().flat_map(BTreeMap::values);
        all.filter(|received| **received >= since).count()
    }

    /// Replaces the notes of an agent here. Only one that leads or led has any: what it
    /// knows must not be lost when it steps down.
    pub fn write_lead_notes(
        &mut self,
        claude_session: &str,
        text: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let (agent, text) = (self.address(claude_session)?.agent, text.trim());
        let own = self.id();
        if !self.has_led(own, &agent) {
            return Err(Refused::Held(Held::NotLeading).into());
        }
        if text.len() > MAX_LEAD_NOTES {
            return Err(Refused::RoomText {
                field: "text of the notes",
                count: text.len(),
                most: MAX_LEAD_NOTES,
            }
            .into());
        }
        let known = self.leads.notes.get(&(own, agent.clone()));
        if known.is_some_and(|(.., before)| before == text) {
            return Ok(());
        }
        let replaced = known.map(|(at, ..)| at.0);
        let notes = LeadNotes {
            agent,
            text: text.to_owned(),
        };
        let notes = Packed::new(&notes).map_err(|_| EngineError::Internal)?;
        self.record_over(replaced, Event::LeadNotes(notes), now)?;
        Ok(())
    }

    fn has_led(&self, machine: MachineId, agent: &Label) -> bool {
        let people = &self.board.people;
        people.choices.all().any(|(at, one)| {
            let named = AgentRef {
                machine: one.machine,
                agent: one.agent.clone(),
            };
            one.machine == machine
                && (one.agent == *agent || people.present(&named, *at).agent == *agent)
        })
    }

    /// What leads wrote down, the present one first and then the latest. Nothing on the
    /// machines of guests.
    pub fn lead_notes(&self) -> Vec<ShownNotes> {
        if !self.is_owners() {
            return Vec::new();
        }
        let lead = self.last_lead();
        let all = self.leads.notes.iter();
        let mut all: Vec<_> = all
            .filter(|((machine, agent), (.., text))| {
                !text.is_empty() && self.has_led(*machine, agent)
            })
            .collect();
        all.sort_by_key(|((machine, agent), (at, ..))| {
            let leads = |lead: &crate::Lead| lead.machine == *machine && lead.agent == *agent;
            let is_present = lead.as_ref().is_some_and(leads);
            (!is_present, std::cmp::Reverse(*at))
        });
        let shown = all
            .into_iter()
            .filter_map(|((machine, agent), (_, at, text))| {
                let by = Address {
                    agent: agent.clone(),
                    machine: self.last_name(*machine)?,
                };
                let text = text.clone();
                Some(ShownNotes { by, at: *at, text })
            });
        shown.collect()
    }
}
