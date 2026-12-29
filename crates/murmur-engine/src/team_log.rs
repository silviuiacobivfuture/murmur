//! Everything the log says about teams, in order of time. What follows from it is
//! worked out by reading it again, so a rename, a yes and a leaving end the same on
//! every machine, whatever arrived first.

use std::{collections::BTreeMap, sync::OnceLock};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{AgentRef, Author, Change, EntryId, TeamPatch};

use crate::{members::Moment, team_state::State};

/// An entry that counts here.
#[derive(Debug)]
pub(crate) enum Step {
    Member {
        team: Label,
        agent: AgentRef,
        member: bool,
        by_owner: bool,
    },
    Set {
        team: Label,
        by: Author,
        patch: TeamPatch,
    },
    Renamed {
        from: AgentRef,
        to: Label,
    },
    Gone(AgentRef),
    /// `None` if this version cannot read the change.
    Asked {
        by: Author,
        why: String,
        change: Option<Change>,
    },
    Answered {
        request: EntryId,
        allow: bool,
        members: Vec<AgentRef>,
    },
}

/// Something that the Human was asked to allow.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) at: u64,
    pub(crate) by: Author,
    pub(crate) why: String,
    pub(crate) change: Option<Change>,
    /// The first answer, and when it was given.
    pub(crate) answer: Option<(bool, u64)>,
}

#[derive(Debug, Default)]
pub(crate) struct Folded {
    pub(crate) state: State,
    pub(crate) asked: BTreeMap<EntryId, Asked>,
}

#[derive(Debug, Default)]
pub(crate) struct Teams {
    /// With when each arrived.
    log: BTreeMap<Moment, (Step, u64)>,
    folded: OnceLock<Folded>,
}

impl Teams {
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

    /// The time of the last entry that a new one has to come after, whatever that
    /// one claims: by a machine of the same Human, or about the same membership.
    pub(crate) fn last(
        &self,
        is_own: impl Fn(MachineId) -> bool,
        about: Option<(&Label, &AgentRef)>,
    ) -> Option<Timestamp> {
        let is_before = |author: MachineId, step: &Step| {
            let same = matches!(step, Step::Member { team, agent, .. }
                if about == Some((team, agent)));
            is_own(author) || same
        };
        let mut log = self.log.iter().rev();
        let last = log.find(|((_, author, _), (step, _))| is_before(*author, step));
        last.map(|((at, ..), _)| *at)
    }
}

impl Folded {
    fn take(&mut self, at: Moment, received: u64, step: &Step) {
        let (time, author, sequence) = at;
        let shown = time.millis.min(received);
        let state = &mut self.state;
        match step {
            Step::Member {
                team,
                agent,
                member,
                by_owner,
            } => {
                if *by_owner {
                    state.set_member(team, agent, *member);
                    state.let_in(team, agent.machine, *member);
                } else {
                    state.wish_member(team, agent, *member);
                }
            }
            Step::Set { team, by, patch } => {
                state.patch(team, patch, &(by.clone(), author, shown));
            }
            Step::Renamed { from, to } => state.rename_agent(from, to),
            Step::Gone(agent) => {
                let agent = state.new_name(agent).unwrap_or_else(|| agent.clone());
                state.remove_agent(&agent);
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
                    if let Some(change) = asked.change.as_ref().filter(|_| *allow) {
                        state.grant(*request, change, members);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use murmur_core::Policy;
    use murmur_proto::ApprovalOf;

    use super::*;

    fn roll(dice: &mut u64, sides: u64) -> u64 {
        *dice ^= *dice << 13;
        *dice ^= *dice >> 7;
        *dice ^= *dice << 17;
        *dice % sides
    }

    fn agent(dice: &mut u64) -> AgentRef {
        AgentRef {
            machine: MachineId([roll(dice, 3) as u8; 32]),
            agent: format!("a{}", roll(dice, 3)).parse().unwrap(),
        }
    }

    fn step(dice: &mut u64, asked: &mut Vec<EntryId>, id: EntryId) -> Step {
        let team = format!("t{}", roll(dice, 2)).parse().unwrap();
        let policy = [None, Some(Policy::Auto), Some(Policy::Ask)][roll(dice, 3) as usize];
        match roll(dice, 8) {
            0..=1 => Step::Member {
                team,
                agent: agent(dice),
                member: roll(dice, 3) > 0,
                by_owner: true,
            },
            2 => Step::Set {
                team,
                by: Author::Human,
                patch: TeamPatch {
                    name: Some(format!("t{}", roll(dice, 3)).parse().unwrap()),
                    deleted: roll(dice, 6) == 0,
                    ..TeamPatch::default()
                },
            },
            3 => Step::Renamed {
                from: agent(dice),
                to: agent(dice).agent,
            },
            4 => Step::Gone(agent(dice)),
            5..=6 => {
                asked.push(id);
                Step::Asked {
                    by: Author::Human,
                    why: String::new(),
                    change: Some(Change::Approval {
                        of: match roll(dice, 2) {
                            0 => ApprovalOf::Team(team),
                            _ => ApprovalOf::Member {
                                team,
                                agent: agent(dice),
                            },
                        },
                        policy,
                    }),
                }
            }
            _ => Step::Answered {
                request: asked[roll(dice, asked.len() as u64) as usize],
                allow: roll(dice, 5) > 0,
                members: (0..5).map(|_| agent(dice)).collect(),
            },
        }
    }

    /// Whether something was read in between or not, and whatever came first.
    #[test]
    fn a_thousand_orders_end_the_same() {
        let mut dice = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..20 {
            let mut asked = vec![EntryId {
                author: MachineId([9; 32]),
                sequence: 1,
            }];
            let seed = dice;
            let mut all = |dice: &mut u64| -> Vec<_> {
                *dice = seed;
                asked.truncate(1);
                let all = (1..=40).map(|sequence| {
                    let author = MachineId([roll(dice, 3) as u8; 32]);
                    let millis = 1_000 + sequence / 3;
                    let time = Timestamp { millis, counter: 0 };
                    let id = EntryId { author, sequence };
                    ((time, author, sequence), step(dice, &mut asked, id))
                });
                all.collect()
            };
            let mut expected = Teams::default();
            for (at, step) in all(&mut dice) {
                expected.learn(at, 5_000, step);
            }
            let expected = format!("{:?}", expected.folded());
            let mut order = dice;
            for _ in 0..50 {
                let mut steps = all(&mut dice);
                let mut teams = Teams::default();
                while !steps.is_empty() {
                    let next = roll(&mut order, steps.len() as u64) as usize;
                    let (at, step) = steps.swap_remove(next);
                    teams.learn(at, 5_000, step);
                    if roll(&mut order, 2) == 0 {
                        teams.folded();
                    }
                }
                assert_eq!(format!("{:?}", teams.folded()), expected);
            }
            dice = order;
        }
    }
}
