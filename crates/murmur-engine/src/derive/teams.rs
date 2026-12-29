//! Which entries about teams, names of agents and changes count here.

use murmur_core::MachineId;
use murmur_proto::{AgentRef, Event};

use crate::{Engine, members::Moment, team_log::Step};

impl Engine {
    pub(super) fn learn_of_teams(&mut self, at: Moment, received: u64, event: &Event) {
        let (_, author, _) = at;
        let step = match event {
            Event::TeamChanged {
                team,
                machine,
                agent,
                member,
            } if self.may_shape(author, *machine) => Step::Member {
                team: team.clone(),
                agent: AgentRef {
                    machine: *machine,
                    agent: agent.clone(),
                },
                member: *member,
                by_owner: self.members.is_owners(author),
            },
            Event::TeamSet { team, by, patch } if self.is_by_owner(author) => {
                // A text that is too long would reach every agent when it starts.
                let Some(patch) = patch.read().ok().filter(|patch| patch.check().is_ok()) else {
                    return;
                };
                Step::Set {
                    team: team.clone(),
                    by: by.clone(),
                    patch,
                }
            }
            Event::AgentRenamed { from, to, .. } if from != to => Step::Renamed {
                from: AgentRef {
                    machine: author,
                    agent: from.clone(),
                },
                to: to.clone(),
            },
            // Its machine may be away, and takes it out itself later.
            Event::AgentDismissed { machine, agent } if self.is_of_same_human(author, *machine) => {
                Step::Gone(AgentRef {
                    machine: *machine,
                    agent: agent.clone(),
                })
            }
            // Each Human decides for themselves.
            Event::ChangeAsked { by, why, change } if self.is_own_word(author) => Step::Asked {
                by: by.clone(),
                why: why.clone(),
                change: change.read().ok(),
            },
            Event::ChangeAnswered {
                request,
                allow,
                members,
            } if self.is_own_word(author) => Step::Answered {
                request: *request,
                allow: *allow,
                members: members.clone(),
            },
            _ => return,
        };
        self.teams.learn(at, received, step);
    }

    fn is_by_owner(&mut self, author: MachineId) -> bool {
        self.note_unsure(author);
        self.members.is_owners(author)
    }

    fn is_of_same_human(&mut self, author: MachineId, machine: MachineId) -> bool {
        self.note_unsure(machine);
        self.members.same_human(author, machine)
    }
}
