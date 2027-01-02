//! Which colour each agent has. Its own machine chooses it once, when the agent joins, and
//! says it to all others. So it is the same everywhere, and never changes while it is there.

use std::collections::BTreeMap;

use murmur_core::MachineId;
use murmur_proto::{AgentInfo, HUES, pick_hue, usual_hue};
use serde::{Deserialize, Serialize};

use super::Agents;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Hues {
    /// Each one that an agent of this room had, also one that left: its messages are still
    /// there. The one that was given up last is at the end.
    used: Vec<u8>,
    /// Those of the agents on other machines now.
    #[serde(skip)]
    there: BTreeMap<MachineId, Vec<u8>>,
}

impl Hues {
    fn note(&mut self, hue: u8) {
        if !self.used.contains(&hue) {
            self.used.push(hue);
        }
    }

    pub(super) fn let_go(&mut self, hue: u8) {
        self.used.retain(|one| *one != hue);
        self.used.push(hue);
    }
}

impl Agents {
    /// What the agents of another machine have. A number that does not exist is no colour.
    pub(crate) fn hold_hues(&mut self, machine: MachineId, agents: &mut [AgentInfo]) {
        for agent in &mut *agents {
            agent.hue = agent.hue.filter(|hue| *hue < HUES);
        }
        let now: Vec<_> = agents
            .iter()
            .map(|agent| agent.hue.unwrap_or_else(|| usual_hue(agent.name.as_str())))
            .collect();
        for hue in &now {
            self.hues.note(*hue);
        }
        let before = self.hues.there.insert(machine, now.clone());
        for hue in before.unwrap_or_default() {
            if !now.contains(&hue) {
                self.hues.let_go(hue);
            }
        }
    }

    /// A machine that is not in the room any more. Its agents still hold their colours.
    pub(crate) fn drop_hues(&mut self, machine: MachineId) {
        for hue in self.hues.there.remove(&machine).unwrap_or_default() {
            self.hues.let_go(hue);
        }
    }

    /// Gives a colour to each agent here that has none, in the order in which they joined.
    pub(crate) fn settle_hues(&mut self) {
        let mut all: Vec<_> = self
            .by_session
            .iter()
            .filter(|(_, agent)| agent.hue.is_none())
            .map(|(session, agent)| (agent.joined, session.clone()))
            .collect();
        all.sort();
        for (_, session) in all {
            let here = self.by_session.values().filter_map(|agent| agent.hue);
            let there = self.hues.there.values().flatten().copied();
            let present: Vec<_> = here.chain(there).collect();
            if let Some(agent) = self.by_session.get_mut(&session) {
                let hue = pick_hue(agent.name.as_str(), &present, &self.hues.used);
                agent.hue = Some(hue);
                self.hues.note(hue);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn join(agents: &mut Agents, name: &str) -> u8 {
        let folder = Path::new("/src").join(name);
        agents.enable(name, None, None, &folder, false, 1).unwrap();
        hue(agents, name)
    }

    fn hue(agents: &mut Agents, session: &str) -> u8 {
        agents.session(session).unwrap().hue.unwrap()
    }

    #[test]
    fn a_colour_stays_whoever_comes_goes_or_gets_another_name() {
        let mut agents = Agents::default();
        let given: Vec<_> = (0..8)
            .map(|n| join(&mut agents, &format!("a{n}")))
            .collect();
        let mut sorted = given.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..HUES).collect::<Vec<_>>());
        agents.disable("a0", None);
        agents.disable("a1", None);
        // All 8 are taken, so the one that was given up first is used again.
        assert_eq!(join(&mut agents, "new"), given[0]);
        agents
            .enable(
                "a5",
                "other".parse().ok(),
                None,
                Path::new("/src"),
                false,
                2,
            )
            .unwrap();
        for (n, own) in given.iter().enumerate().take(8).skip(2) {
            assert_eq!(hue(&mut agents, &format!("a{n}")), *own, "a{n}");
        }
    }

    #[test]
    fn one_that_left_holds_its_colour_while_others_are_free() {
        let mut agents = Agents::default();
        let first = join(&mut agents, "api");
        agents.disable("api", None);
        let text = serde_json::to_vec(&agents).unwrap();
        let mut agents: Agents = serde_json::from_slice(&text).unwrap();
        let next = agents.enable("2", None, None, Path::new("/src/api"), false, 1);
        next.unwrap();
        assert_ne!(hue(&mut agents, "2"), first);
    }

    #[test]
    fn a_colour_of_another_machine_is_not_given_here() {
        let mut agents = Agents::default();
        let wanted = usual_hue("api");
        join(&mut agents, "api");
        let mut there = agents.list();
        there[0].hue = Some(200);
        let mut others = Agents::default();
        others.hold_hues(MachineId([7; 32]), &mut there);
        // That number is no colour, so the one of its name counts.
        assert_eq!(there[0].hue, None);
        assert_ne!(join(&mut others, "api"), wanted);
    }
}
