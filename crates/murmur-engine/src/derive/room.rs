//! Which entries about how the room works, names of agents and changes count here.

use murmur_core::MachineId;
use murmur_proto::{AgentRef, Change, Event, OldChange, Packed};

use crate::{
    Engine,
    members::Moment,
    room_log::{Step, Wish},
};

impl Engine {
    pub(super) fn learn_of_room(&mut self, at: Moment, received: u64, event: &Event) {
        let (_, author, _) = at;
        let step = match event {
            Event::TeamChanged {
                team,
                machine,
                agent,
                member,
            } if self.may_shape(author, *machine) => Step::OldMember {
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
                let Some(patch) = patch.read().ok() else {
                    return;
                };
                Step::OldSet {
                    team: team.clone(),
                    by: by.clone(),
                    patch,
                }
            }
            Event::RoomSet { by, patch } if self.is_by_owner(author) => {
                // A text that is too long would reach every agent when it starts.
                let Some(patch) = patch.read().ok().filter(|patch| patch.check().is_ok()) else {
                    return;
                };
                Step::Set {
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
                change: read_wish(change),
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
        self.room_log.learn(at, received, step);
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

fn read_wish(change: &Packed<Change>) -> Wish {
    if let Ok(change) = change.read() {
        return Wish::Now(change);
    }
    let old = Packed::<OldChange>::raw(change.as_str().to_owned());
    old.read().map_or(Wish::Unreadable, Wish::Old)
}
