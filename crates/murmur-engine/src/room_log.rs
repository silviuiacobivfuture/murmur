//! Everything the log says about how a room works, in order of time. What follows from
//! it is worked out by reading it again, so a rename, a yes and a leaving end the same on
//! every machine, whatever arrived first.

use std::{collections::BTreeMap, sync::OnceLock};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, ContextEntry, EntryId, OldChange, RoomPatch, TeamPatch,
};

use crate::{
    contexts::text::{Stamp, version_id},
    members::Moment,
    old_teams::OldTeams,
    room_state::State,
};

/// An entry that counts here.
#[derive(Debug)]
pub(crate) enum Step {
    Set {
        by: Author,
        patch: RoomPatch,
    },
    Renamed {
        from: AgentRef,
        to: Label,
    },
    Gone(AgentRef),
    /// A text for one agent.
    Context {
        agent: AgentRef,
        entry: ContextEntry,
    },
    /// What other Humans may read of it.
    Shown {
        agent: AgentRef,
        text: Option<String>,
    },
    Asked {
        by: Author,
        why: String,
        change: Wish,
    },
    Answered {
        request: EntryId,
        allow: bool,
        members: Vec<AgentRef>,
    },
    /// Until 0.4.
    OldMember {
        team: Label,
        agent: AgentRef,
        member: bool,
        by_owner: bool,
    },
    /// Until 0.4.
    OldSet {
        team: Label,
        by: Author,
        patch: TeamPatch,
    },
}

/// What somebody asks for.
#[derive(Debug, Clone)]
pub(crate) enum Wish {
    Now(Change),
    /// About a team. It counts if it was allowed then, and nobody can allow it now.
    Old(OldChange),
    /// This version cannot read it.
    Unreadable,
}

impl Wish {
    pub(crate) fn change(&self) -> Option<&Change> {
        match self {
            Self::Now(change) => Some(change),
            Self::Old(_) | Self::Unreadable => None,
        }
    }

    pub(crate) fn is_old(&self) -> bool {
        matches!(self, Self::Old(_))
    }
}

/// Something that the Human was asked to allow.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) at: u64,
    pub(crate) by: Author,
    pub(crate) why: String,
    pub(crate) change: Wish,
    /// The first answer, and when it was given.
    pub(crate) answer: Option<(bool, u64)>,
}

#[derive(Debug, Default)]
pub(crate) struct Folded {
    pub(crate) state: State,
    old: OldTeams,
    /// Somebody said something about the room itself, so teams count no longer.
    is_new: bool,
    pub(crate) asked: BTreeMap<EntryId, Asked>,
}

#[derive(Debug, Default)]
pub(crate) struct RoomLog {
    /// With when each arrived.
    log: BTreeMap<Moment, (Step, u64)>,
    folded: OnceLock<Folded>,
}

impl RoomLog {
    pub(crate) fn learn(&mut self, at: Moment, received: u64, step: Step) {
        let is_last = self.log.last_key_value().is_none_or(|(last, _)| *last < at);
        match self.folded.get_mut() {
            Some(folded) if is_last => folded.take(at, received, &step),
            Some(_) => _ = self.folded.take(),
            None => {}
        }
        self.log.insert(at, (step, received));
    }

    pub(crate) fn folded(&self) -> &Folded {
        self.folded.get_or_init(|| {
            let mut folded = Folded::default();
            for (at, (step, received)) in &self.log {
                folded.take(*at, *received, step);
            }
            folded
        })
    }

    pub(crate) fn state(&self) -> &State {
        &self.folded().state
    }

    /// The time of the last entry by a machine of the same Human. A new one has to come
    /// after it, whatever that one claims.
    pub(crate) fn last(&self, is_own: impl Fn(MachineId) -> bool) -> Option<Timestamp> {
        let mut log = self.log.keys().rev();
        log.find(|(_, author, _)| is_own(*author))
            .map(|(at, ..)| *at)
    }
}

/// Whether a change says how the room itself works.
fn is_about_room(change: &Change) -> bool {
    matches!(
        change,
        Change::Approval {
            of: ApprovalOf::Room,
            ..
        } | Change::Timed {
            of: ApprovalOf::Room,
            ..
        } | Change::Include { .. }
            | Change::Work { .. }
            | Change::RoomTasks { .. }
            | Change::RoomFinisher { .. }
            | Change::RoomLeadBegins { .. }
            | Change::Level { .. }
            | Change::Program { .. }
            | Change::Pace { .. }
    )
}

impl Folded {
    fn take(&mut self, at: Moment, received: u64, step: &Step) {
        let (time, author, sequence) = at;
        let shown = time.millis.min(received);
        let state = &mut self.state;
        match step {
            Step::Set { by, patch } => {
                self.is_new = true;
                let id = version_id(author, sequence);
                state.patch(patch, &(by.clone(), author, shown), &id);
            }
            Step::Context { agent, entry } => {
                let agent = state.new_name(agent).unwrap_or_else(|| agent.clone());
                let stamp = Stamp {
                    id: version_id(author, sequence),
                    over: entry.over.clone(),
                    from: entry.from.clone(),
                };
                let by = (entry.by.clone(), author, shown);
                let held = state.texts.entry(agent).or_default();
                held.write(Some(&entry.text), &by, stamp);
            }
            Step::Shown { agent, text } => {
                let agent = state.new_name(agent).unwrap_or_else(|| agent.clone());
                match text {
                    Some(text) => _ = state.shown.insert(agent, text.clone()),
                    None => _ = state.shown.remove(&agent),
                }
            }
            Step::Renamed { from, to } => {
                self.old.rename_agent(from, to);
                state.rename_agent(from, to);
            }
            Step::Gone(agent) if agent.machine == author => {
                self.old.free_name(agent);
                state.free_name(agent);
            }
            // Another machine may not know its present name yet.
            Step::Gone(agent) => {
                let agent = state.new_name(agent).unwrap_or_else(|| agent.clone());
                self.old.remove_agent(&agent);
                state.remove_agent(&agent);
            }
            Step::OldMember {
                team,
                agent,
                member,
                by_owner,
            } => {
                match by_owner {
                    true => self.old.set_member(team, agent, *member),
                    false => self.old.wish_member(team, agent, *member),
                }
                self.convert();
            }
            Step::OldSet { team, by, patch } => {
                self.old.patch(team, patch, &(by.clone(), author, shown));
                self.convert();
            }
            Step::Asked { by, why, change } => {
                let asked = Asked {
                    at: shown,
                    by: by.clone(),
                    why: why.clone(),
                    change: change.clone(),
                    answer: None,
                };
                self.asked.insert(EntryId { author, sequence }, asked);
            }
            Step::Answered {
                request,
                allow,
                members,
            } => {
                // An answer that is older than its request was made up in advance,
                // so that it still counts after its machine was removed.
                let Some(asked) = self.asked.get_mut(request) else {
                    return;
                };
                if asked.answer.is_none() {
                    asked.answer = Some((*allow, shown));
                    if let (true, Some(change)) = (*allow, asked.change.change()) {
                        state.bound(*request, change, shown);
                    }
                    match &asked.change {
                        // What a team said about a member counted before what the
                        // Human set for the agent itself. An entry about
                        // the room comes before a later one, see `leave_teams`.
                        Wish::Now(
                            Change::Approval {
                                of: ApprovalOf::Agent(_),
                                ..
                            }
                            | Change::Timed {
                                of: ApprovalOf::Agent(_),
                                ..
                            },
                        ) if *allow && !self.is_new => {}
                        Wish::Now(change) if *allow => {
                            self.is_new |= is_about_room(change);
                            state.grant(*request, &change.plain(), members);
                            state.phase_began(change, shown);
                        }
                        Wish::Old(change) if *allow => {
                            self.old.grant(*request, change, members);
                            self.convert();
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn convert(&mut self) {
        if !self.is_new {
            self.state.take_over(self.old.convert());
        }
    }
}

#[cfg(test)]
mod tests;
