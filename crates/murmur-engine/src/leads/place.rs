//! Which machine starts the next lead: who said so first, and why it was that one. Each
//! machine speaks only for itself.

use std::collections::BTreeMap;

use murmur_core::MachineId;
use murmur_proto::{EntryId, LEAD_BEGIN, LeadGone, LeadStep, PlaceWhy, Record};

use crate::{Engine, EngineError, members::Moment};

type Why = (PlaceWhy, Record);

/// By the choice that a machine starts one in place of, and by that machine.
#[derive(Debug, Default)]
pub(super) struct Places(BTreeMap<(EntryId, MachineId), (Moment, Why)>);

impl Places {
    pub(super) fn note(&mut self, at: Moment, replaces: EntryId, why: Why) {
        let held = self.0.entry((replaces, at.1)).or_insert((at, why));
        if held.0 < at {
            *held = (at, why);
        }
    }
}

impl Engine {
    /// The choice that a new lead follows. While nobody ever led, all machines have the
    /// same word for that.
    pub fn to_follow(&self) -> EntryId {
        self.last_lead().map_or(LEAD_BEGIN, |lead| lead.chosen)
    }

    /// Says that this machine starts a Claude in place of the present lead, or as the first
    /// one, and why it is this machine.
    pub fn claim_lead_start(
        &mut self,
        why: LeadGone,
        (place, record): (PlaceWhy, Record),
        now: u64,
    ) -> Result<(), EngineError> {
        self.require_owner()?;
        let replaces = self.to_follow();
        self.transact(now, |engine| {
            // `to_follow` of a machine that is not sure would be another one.
            engine.keep_lead(true, now)?;
            engine.step(&LeadStep::Starts { replaces, why }, now)?;
            let placed = LeadStep::Placed {
                replaces,
                why: place,
                record,
            };
            engine.step(&placed, now)?;
            Ok(())
        })
    }

    /// The machines that said that they start one in place of the present lead, each with
    /// its last word and when that arrived here. The first one first.
    pub fn lead_starts(&self) -> Vec<(MachineId, u64)> {
        let starts = self.leads.starts.get(&self.to_follow());
        let mut last: BTreeMap<MachineId, (Moment, u64)> = BTreeMap::new();
        for (at, received) in starts.into_iter().flatten() {
            if self.is_own_member(at.1) {
                last.insert(at.1, (*at, *received));
            }
        }
        let mut all: Vec<_> = last.into_values().collect();
        all.sort_unstable();
        let all = all.into_iter();
        all.map(|((_, machine, _), received)| (machine, received))
            .collect()
    }

    /// When each start of a lead for this room became known here, by the clock of this
    /// machine.
    pub fn lead_start_times(&self) -> Vec<u64> {
        let all = self.leads.starts.values().flat_map(BTreeMap::values);
        all.copied().collect()
    }

    /// Why murmur chose the present lead and its machine, in one sentence. `None` if the
    /// Human chose it, until 0.8.
    pub fn lead_place(&self) -> Option<String> {
        let choices = &self.board.people.choices;
        let (mut at, mut choice) = choices.at(None)?;
        // Its other name says nothing about why.
        let (replaces, started) = loop {
            let taken = choice.taken.as_ref()?;
            match &taken.why {
                Some((_, started)) => break (taken.replaces, *started),
                None => (at, choice) = choices.named(taken.replaces)?,
            }
        };
        let machine = self.last_name(choice.machine)?;
        if !started {
            return Some(format!(
                "It was already on {machine} and could lead, so murmur did not start a new one."
            ));
        }
        let (noted, (why, record)) = self.leads.places.0.get(&(replaces, choice.machine))?;
        (*noted < at).then(|| why.words(&machine, record))
    }
}
