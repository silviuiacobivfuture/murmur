//! What people on the net ask this Human for who share no room: to join one, or an agent.
//!
//! The machine that is asked writes it down for the other machines of its Human, and only
//! these can answer. Nobody else has these entries or can write any: what another person
//! writes of this kind counts for nothing.
//!
//! A no wins over a yes, as for `lend`. Only the machine that was asked gives the
//! invitation, once, so that two machines that say yes at once let one person in.

mod acts;

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_proto::{
    AGENT_KNOCK_MILLIS, BlockedSource, EntryId, KNOCK_MILLIS, Knock, KnockInfo, KnockWant, MAX_WHY,
    PersonBond,
};

use crate::{Engine, members::Moment};

#[derive(Debug)]
struct Asked {
    at: Moment,
    knock: Knock,
    from: murmur_core::MachineId,
    source: String,
}

#[derive(Debug)]
struct Answered {
    at: Moment,
    seen: [u8; 32],
    no: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Knocks {
    asked: BTreeMap<EntryId, Asked>,
    answered: BTreeMap<EntryId, Vec<Answered>>,
    back: BTreeMap<EntryId, Vec<Moment>>,
    shown: Vec<(Moment, bool)>,
    blocked: Vec<(Moment, BlockedSource, bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnockState {
    Waits,
    No(String),
    Yes,
    Expired,
    Back,
}

/// A request and what this Human said about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Knocked {
    pub id: EntryId,
    pub knock: Knock,
    pub source: String,
    pub at: u64,
    pub state: KnockState,
}

impl Engine {
    pub(crate) fn learn_knock(&mut self, id: EntryId, at: Moment, bond: PersonBond) {
        let knocks = &mut self.knocks;
        match bond {
            PersonBond::Knocked {
                knock,
                from,
                source,
            } if knock.why.len() <= MAX_WHY => {
                let asked = Asked {
                    at,
                    knock,
                    from,
                    source,
                };
                knocks.asked.insert(id, asked);
            }
            PersonBond::KnockAnswered { knock, seen, no } => {
                let answered = Answered { at, seen, no };
                knocks.answered.entry(knock).or_default().push(answered);
            }
            PersonBond::KnockBack { knock } => knocks.back.entry(knock).or_default().push(at),
            PersonBond::RoomShown { shown } => knocks.shown.push((at, shown)),
            PersonBond::SourceBlocked {
                source,
                name,
                blocked,
            } => {
                let one = BlockedSource { source, name };
                knocks.blocked.push((at, one, blocked));
            }
            _ => {}
        }
    }

    /// Whether a machine that this Human has in the room wrote it.
    fn is_ours(&self, at: &Moment) -> bool {
        self.members.contains(at.1) && self.members.same_human(at.1, self.id())
    }

    fn judge_knock(&self, id: EntryId, asked: &Asked, now: u64) -> Option<Knocked> {
        if !self.is_ours(&asked.at) {
            return None;
        }
        let at = asked.at.0.millis;
        let mark = self.mark(id);
        let answers = self.knocks.answered.get(&id).into_iter().flatten();
        let counts = |one: &&Answered| self.is_ours(&one.at) && Some(one.seen) == mark;
        let answers: Vec<_> = answers.filter(counts).collect();
        let no = answers
            .iter()
            .filter_map(|one| Some((one.at, one.no.as_ref()?)))
            .min();
        let back = self.knocks.back.get(&id).into_iter().flatten();
        let limit = match asked.knock.want {
            KnockWant::Join { .. } => KNOCK_MILLIS,
            KnockWant::Agent { .. } => AGENT_KNOCK_MILLIS,
        };
        let state = if let Some((_, why)) = no {
            KnockState::No(why.clone())
        } else if back.filter(|at| self.is_ours(at)).count() > 0 {
            KnockState::Back
        } else if !answers.is_empty() {
            KnockState::Yes
        } else if now >= at.saturating_add(limit) {
            KnockState::Expired
        } else {
            KnockState::Waits
        };
        Some(Knocked {
            id,
            knock: asked.knock.clone(),
            source: asked.source.clone(),
            at,
            state,
        })
    }

    /// The request of this one, told apart by what only its machine knows.
    pub fn knock_of(&self, nonce: &str, from: murmur_core::MachineId, now: u64) -> Option<Knocked> {
        let mut all = self.knocks.asked.iter();
        let is_it = |asked: &Asked| asked.knock.nonce == nonce && asked.from == from;
        let (id, asked) = all.find(|(_, asked)| is_it(asked))?;
        self.judge_knock(*id, asked, now)
    }

    pub fn knocked(&self, id: EntryId, now: u64) -> Option<Knocked> {
        self.judge_knock(id, self.knocks.asked.get(&id)?, now)
    }

    /// For the Inbox, oldest first.
    pub fn knocks_waiting(&self, now: u64) -> Vec<KnockInfo> {
        let asked = self.knocks.asked.iter();
        let all = asked.filter_map(|(id, asked)| self.judge_knock(*id, asked, now));
        let waits = all.filter(|one| one.state == KnockState::Waits);
        let mut open: Vec<_> = waits
            .filter(|one| !self.is_source_blocked(&one.source))
            .map(|one| {
                let (agent_for, millis) = match one.knock.want {
                    KnockWant::Join { .. } => (None, None),
                    KnockWant::Agent { room, millis, .. } => (Some(room), millis),
                };
                KnockInfo {
                    id: one.id,
                    name: one.knock.name,
                    source: one.source,
                    why: one.knock.why,
                    agent_for,
                    millis,
                    at: one.at,
                }
            })
            .collect();
        open.sort_by_key(|one| one.at);
        open
    }

    /// Whether others on the net see this room. Only its owner can say so.
    pub fn is_room_shown(&self) -> bool {
        let said = self.knocks.shown.iter();
        let last = said.filter(|(at, _)| self.is_ours(at)).max();
        self.is_owners() && last.is_some_and(|(_, shown)| *shown)
    }

    pub fn blocked_sources(&self) -> Vec<BlockedSource> {
        let mut last: BTreeMap<&str, (Moment, &BlockedSource, bool)> = BTreeMap::new();
        for (at, one, blocked) in &self.knocks.blocked {
            if self.is_ours(at) {
                let held = last.entry(&one.source).or_insert((*at, one, *blocked));
                if held.0 < *at {
                    *held = (*at, one, *blocked);
                }
            }
        }
        let blocked = last.into_values().filter(|(_, _, blocked)| *blocked);
        blocked.map(|(_, one, _)| one.clone()).collect()
    }

    pub fn is_source_blocked(&self, source: &str) -> bool {
        self.blocked_sources()
            .iter()
            .any(|one| one.source == source)
    }

    /// Whether somebody in the room has this name already.
    pub fn is_human_name_free(&self, name: &Label) -> bool {
        self.check_human_name(name).is_ok()
    }
}
