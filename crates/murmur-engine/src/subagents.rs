//! The agents that a Claude instance starts for parts of its own work, and
//! other facts about agents here that the daemon shares.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId};
use murmur_proto::Subagent;

use crate::{Engine, EngineError, agents::one_line};

/// Shown at once for one agent. Older ones are dropped first.
const MAX_SUBAGENTS: usize = 50;
/// One that is still listed after this long ended without saying so.
const MAX_AGE_MILLIS: u64 = 24 * 60 * 60 * 1000;
const MAX_NAME: usize = 80;

impl Engine {
    /// Notes that a subagent started or ended.
    pub fn subagent(
        &mut self,
        claude_session: &str,
        id: String,
        kind: &str,
        running: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let known = &mut self.agents.session(claude_session)?.subagents;
        known.retain(|one| one.id != id && one.since.saturating_add(MAX_AGE_MILLIS) > now);
        if running {
            if known.len() >= MAX_SUBAGENTS {
                known.remove(0);
            }
            known.push(Subagent {
                id: one_line(&id, MAX_NAME),
                kind: one_line(kind, MAX_NAME),
                since: now,
            });
        }
        Ok(())
    }

    /// Running subagents of the agents here.
    pub fn subagents(&self) -> BTreeMap<Label, Vec<Subagent>> {
        self.agents
            .iter()
            .filter(|(_, agent)| !agent.subagents.is_empty())
            .map(|(_, agent)| (agent.name.clone(), agent.subagents.clone()))
            .collect()
    }

    /// Agents here whose Claude session is wanted.
    pub fn agents_where(&self, wanted: impl Fn(&str) -> bool) -> Vec<Label> {
        let all = self.agents.iter().filter(|(session, _)| wanted(session));
        all.map(|(_, agent)| agent.name.clone()).collect()
    }

    /// The Claude session of an agent here.
    pub fn session_named(&self, agent: &Label) -> Option<String> {
        self.agents.session_of(agent)
    }

    /// The machine of an agent that exists.
    pub fn find_agent(&self, agent: &Address) -> Result<MachineId, EngineError> {
        self.require_agent(agent)?;
        self.require_machine(&agent.machine)
    }
}
