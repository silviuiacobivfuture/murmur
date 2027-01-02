//! Agents are renamed when their Claude session gets a new title, and machines
//! can be renamed too. This keeps track of it, so a conversation stays the same
//! one under its new name.

use std::collections::{HashMap, HashSet};

use murmur_core::{Address, Label, MachineId, Recipient};
use murmur_proto::{AgentInfo, Item, MachineInfo, Message, Sender, Status};

#[derive(Default)]
pub struct Names {
    /// Every machine seen so far, by its current name.
    machines: HashMap<MachineId, Label>,
    /// From a former agent name to the one that replaced it.
    agents: HashMap<(MachineId, Label), Label>,
}

/// What changed its name between two states.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Renames {
    agents: Vec<(Address, Address)>,
    machines: Vec<(Label, Label)>,
}

impl Renames {
    pub fn is_empty(&self) -> bool {
        self.agents.is_empty() && self.machines.is_empty()
    }

    /// The new address. All renames apply at once, so names can be swapped.
    pub fn address(&self, old: &Address) -> Address {
        if let Some((_, new)) = self.agents.iter().find(|(from, _)| from == old) {
            return new.clone();
        }
        let machine = self.machines.iter().find(|(from, _)| *from == old.machine);
        Address {
            agent: old.agent.clone(),
            machine: machine.map_or(&old.machine, |(_, to)| to).clone(),
        }
    }

    pub fn recipient(&self, old: &Recipient) -> Recipient {
        match old {
            Recipient::Agent(address) => Recipient::Agent(self.address(address)),
            Recipient::Group(_) => old.clone(),
        }
    }
}

impl Names {
    /// Compares two states and returns what was renamed.
    ///
    /// Machines are recognised by their key. The daemon does not say which
    /// agent was renamed, so an agent counts as renamed only if exactly one
    /// disappeared and one appeared in the same folder. If it is unclear,
    /// nothing moves. That is safe, because the daemon still delivers messages
    /// sent to a former name.
    pub fn update(&mut self, old: Option<&Status>, new: &Status) -> Renames {
        let mut renames = Renames::default();
        for machine in &new.machines {
            self.machines.insert(machine.id, machine.name.clone());
            let before = old.and_then(|old| old.machines.iter().find(|m| m.id == machine.id));
            if let Some(before) = before {
                self.compare(before, machine, &mut renames);
            }
            // A name in use again belongs to whoever has it now.
            for agent in &machine.agents {
                self.agents.remove(&(machine.id, agent.name.clone()));
            }
        }
        renames
    }

    fn compare(&mut self, before: &MachineInfo, after: &MachineInfo, renames: &mut Renames) {
        if before.name != after.name {
            renames
                .machines
                .push((before.name.clone(), after.name.clone()));
        }
        for (from, to) in renamed_agents(before, after) {
            renames
                .agents
                .push((address(before, from), address(after, to)));
            self.agents
                .insert((after.id, from.name.clone()), to.name.clone());
        }
    }

    /// The current address for one that was recorded earlier.
    fn current(&self, id: MachineId, recorded: &Address) -> Address {
        let mut agent = &recorded.agent;
        // A chain is at most as long as the map, even if it were a circle.
        for _ in 0..self.agents.len() {
            match self.agents.get(&(id, agent.clone())) {
                Some(next) => agent = next,
                None => break,
            }
        }
        Address {
            agent: agent.clone(),
            machine: self.machines.get(&id).unwrap_or(&recorded.machine).clone(),
        }
    }

    /// What an agent is called now that was noted earlier.
    pub fn now(&self, machine: MachineId, agent: &Label) -> Label {
        let noted = Address {
            agent: agent.clone(),
            machine: agent.clone(),
        };
        self.current(machine, &noted).agent
    }

    pub fn receiver(&self, message: &Message) -> Address {
        self.current(message.machine, &message.to)
    }

    /// The agent on whose behalf Claude Code asks something.
    pub fn asker(&self, item: &Item, from: &Label) -> Address {
        self.current(
            item.id.author,
            &Address {
                agent: from.clone(),
                machine: item.machine.clone(),
            },
        )
    }

    /// The agent that wrote a message, or `None` for the Human.
    pub fn author(&self, item: &Item, message: &Message) -> Option<Address> {
        match &message.from {
            Sender::User => None,
            Sender::Agent(agent) => Some(self.current(
                item.id.author,
                &Address {
                    agent: agent.clone(),
                    machine: item.machine.clone(),
                },
            )),
        }
    }
}

pub fn address(machine: &MachineInfo, agent: &AgentInfo) -> Address {
    Address {
        agent: agent.name.clone(),
        machine: machine.name.clone(),
    }
}

fn renamed_agents<'a>(
    before: &'a MachineInfo,
    after: &'a MachineInfo,
) -> Vec<(&'a AgentInfo, &'a AgentInfo)> {
    let names = |machine: &'a MachineInfo| -> HashSet<&'a Label> {
        machine.agents.iter().map(|agent| &agent.name).collect()
    };
    let (known, present) = (names(before), names(after));
    let old = before.agents.iter();
    let gone: Vec<_> = old.filter(|agent| !present.contains(&agent.name)).collect();
    let new = after.agents.iter();
    let fresh: Vec<_> = new.filter(|agent| !known.contains(&agent.name)).collect();
    gone.iter()
        .filter_map(|old| {
            let same_folder = |agent: &&&AgentInfo| agent.folder == old.folder;
            let mut candidates = fresh.iter().filter(same_folder);
            let new = candidates.next()?;
            let clear = candidates.next().is_none() && gone.iter().filter(same_folder).count() == 1;
            clear.then_some((*old, *new))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use murmur_core::Policy;
    use murmur_proto::AgentStatus;

    pub(crate) fn status(agents: &[(&str, &str)]) -> Status {
        Status {
            version: String::new(),
            room: None,
            machines: vec![MachineInfo {
                id: MachineId([1; 32]),
                name: "desk".parse().unwrap(),
                is_this: true,
                online: true,
                round_trip_micros: None,
                queued: 0,
                agents: agents
                    .iter()
                    .map(|(name, folder)| AgentInfo {
                        name: name.parse().unwrap(),
                        title: String::new(),
                        status: AgentStatus::Idle,
                        policy: Policy::resolve(None, None),
                        folder: (*folder).into(),
                        activity: String::new(),
                        since: 0,
                        joined: 0,
                        hue: None,
                    })
                    .collect(),
                facts: None,
                human: None,
                is_foreign: false,
            }],
            teams: [],
            approvals: vec![],
            transfers: vec![],
            web: None,
            phones: vec![],
            devices: vec![],
            pin_set: false,
            problems: vec![],
            lead: None,
            questions: vec![],
            popups: Default::default(),
            fast_sending: false,
            net: None,
            visits: Vec::new(),
            rooms: Vec::new(),
            humans: vec![],
            invitations: vec![],
            paste: None,
            roles: murmur_proto::Roles::default(),
            dialogs: Vec::new(),
            ..Status::default()
        }
    }

    fn at(name: &str) -> Address {
        format!("{name}@desk").parse().unwrap()
    }

    fn current(names: &Names, name: &str) -> Address {
        names.current(MachineId([1; 32]), &at(name))
    }

    #[test]
    fn a_renamed_agent_is_followed_through_several_names() {
        let mut names = Names::default();
        let states = [
            status(&[("a", "/x"), ("other", "/y")]),
            status(&[("b", "/x"), ("other", "/y")]),
            status(&[("c", "/x"), ("other", "/y")]),
        ];
        let renames = names.update(Some(&states[0]), &states[1]);
        assert_eq!(renames.address(&at("a")), at("b"));
        assert_eq!(renames.address(&at("other")), at("other"));
        names.update(Some(&states[1]), &states[2]);
        assert_eq!(current(&names, "a"), at("c"));
        // Back to the first name: no circle remains.
        names.update(Some(&states[2]), &states[0]);
        assert_eq!(current(&names, "b"), at("a"));
        assert_eq!(current(&names, "a"), at("a"));
    }

    #[test]
    fn a_renamed_machine_takes_its_agents_along() {
        let mut names = Names::default();
        let old = status(&[("a", "/x"), ("b", "/y")]);
        let mut new = status(&[("a", "/x"), ("c", "/y")]);
        new.machines[0].name = "tower".parse().unwrap();
        let renames = names.update(Some(&old), &new);
        for (from, to) in [("a", "a@tower"), ("b", "c@tower"), ("gone", "gone@tower")] {
            assert_eq!(renames.address(&at(from)), to.parse().unwrap());
        }
        assert_eq!(current(&names, "b"), "c@tower".parse().unwrap());
    }

    #[test]
    fn an_unclear_change_moves_nothing() {
        let mut names = Names::default();
        let two = status(&[("a", "/x"), ("b", "/x")]);
        for new in [
            status(&[("c", "/x"), ("d", "/x")]),
            status(&[("b", "/x")]),
            status(&[("b", "/x"), ("c", "/z")]),
        ] {
            assert!(names.update(Some(&two), &new).is_empty());
        }
        assert_eq!(current(&names, "a"), at("a"));
    }
}
