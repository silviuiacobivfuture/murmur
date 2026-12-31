//! The agents that a Claude instance starts for parts of its own work, and
//! other facts about agents here that the daemon shares. What the Human writes to
//! one of them is in `asides`.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId, has_secret};
use murmur_proto::{AgentStatus, EndedSubagent, NamedSubagent, Subagent, SubagentEnd};

use crate::{
    Engine, EngineError,
    agents::{Agent, one_line},
};

/// Shown at once for one agent. Older ones are dropped first.
const MAX_SUBAGENTS: usize = 50;
/// One that is still listed after this long ended without saying so.
const MAX_AGE_MILLIS: u64 = 24 * 60 * 60 * 1000;
const MAX_NAME: usize = 80;
/// Of a task, and of what one does now.
const MAX_FEW_WORDS: usize = 100;
/// How long and how many are shown after they ended, for each agent.
const ENDED_MILLIS: u64 = 30 * 60 * 1000;
const MAX_ENDED: usize = 10;
const MAX_SAID: usize = 300;
/// Beyond these, for all agents together, only the plain list of those that run
/// is told. What a machine says about itself has a limit.
const MANY_RUNNING: usize = 100;
const MANY_ENDED: usize = 50;

impl Agent {
    pub(crate) fn runs(&self, subagent: &str) -> bool {
        self.subagents.iter().any(|one| one.id == subagent)
    }

    /// Returns whether it was not known to run.
    fn begin_subagent(&mut self, id: &str, kind: &str, now: u64) -> bool {
        if self.runs(id) {
            return false;
        }
        let known = &mut self.subagents;
        known.retain(|one| one.since.saturating_add(MAX_AGE_MILLIS) > now);
        if known.len() >= MAX_SUBAGENTS {
            known.remove(0);
        }
        // One that its agent woke goes on with the same task.
        let before = self.ended.iter().position(|one| one.id == id);
        let before = before.map(|at| self.ended.remove(at));
        known.push(Subagent {
            id: id.to_owned(),
            kind: one_line(kind, MAX_NAME),
            since: now,
            task: before.map_or_else(String::new, |one| one.task),
            doing: String::new(),
        });
        true
    }

    /// Returns whether it was known to run.
    fn end_subagent(&mut self, id: &str, how: SubagentEnd, said: &str, now: u64) -> bool {
        let Some(at) = self.subagents.iter().position(|one| one.id == id) else {
            return false;
        };
        let one = self.subagents.remove(at);
        let words = said.split_whitespace().collect::<Vec<_>>().join(" ");
        self.ended.push(EndedSubagent {
            id: one.id,
            kind: one.kind,
            task: one.task,
            since: one.since,
            at: now,
            how,
            said: match has_secret(said) {
                true => String::new(),
                false => one_line(&words, MAX_SAID),
            },
        });
        let surplus = self.ended.len().saturating_sub(MAX_ENDED);
        self.ended.drain(..surplus);
        true
    }

    /// They end with their Claude. Returns whether there were any.
    pub(crate) fn end_subagents(&mut self, now: u64) -> bool {
        let ids: Vec<_> = self.subagents.iter().map(|one| one.id.clone()).collect();
        for id in &ids {
            self.end_subagent(id, SubagentEnd::WithClaude, "", now);
        }
        !ids.is_empty()
    }
}

/// The ID of a subagent becomes part of a file name, and of a request to an agent.
fn is_id(id: &str) -> bool {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    (1..=MAX_NAME).contains(&id.len()) && id.bytes().all(is_plain)
}

impl Engine {
    /// Notes that a subagent runs. It says so itself, so one that was not known
    /// before counts from now on.
    pub fn subagent_runs(
        &mut self,
        claude_session: &str,
        id: &str,
        kind: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let agent = self.agents.session(claude_session)?;
        // After a start of the daemon nothing else may say so for a long time.
        if agent.status == AgentStatus::Offline {
            agent.set_status(AgentStatus::Working, now);
        }
        if !is_id(id) || !agent.begin_subagent(id, kind, now) {
            return Ok(());
        }
        self.transact(now, Self::save_agents)
    }

    /// Whether `subagent_runs` would change nothing.
    pub fn knows_subagent(&mut self, claude_session: &str, id: &str) -> Result<bool, EngineError> {
        let agent = self.agents.session(claude_session)?;
        Ok(agent.runs(id) && agent.status != AgentStatus::Offline)
    }

    /// Notes that a subagent ended. What still waits for it never arrives.
    pub fn subagent_ended(
        &mut self,
        claude_session: &str,
        id: &str,
        how: SubagentEnd,
        said: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let agent = self.agents.session(claude_session)?;
        if !agent.end_subagent(id, how, said, now) {
            return Ok(());
        }
        self.transact(now, |engine| {
            engine.save_agents()?;
            engine.route_asides(now)
        })
    }

    /// Adds what was found out about a running subagent, if it is not empty.
    /// Returns whether that is new.
    pub fn describe_subagent(
        &mut self,
        claude_session: &str,
        id: &str,
        task: &str,
        doing: &str,
    ) -> Result<bool, EngineError> {
        let known = &mut self.agents.session(claude_session)?.subagents;
        let Some(one) = known.iter_mut().find(|one| one.id == id) else {
            return Ok(false);
        };
        let mut is_new = false;
        for (field, text) in [(&mut one.task, task), (&mut one.doing, doing)] {
            let text = one_line(text, MAX_FEW_WORDS);
            if !text.is_empty() && *field != text && !has_secret(&text) {
                *field = text;
                is_new = true;
            }
        }
        Ok(is_new)
    }

    /// Running subagents of the agents here.
    pub fn subagents(&self) -> BTreeMap<Label, Vec<Subagent>> {
        let all = || self.agents.iter().map(|(_, agent)| agent);
        let count: usize = all().map(|agent| agent.subagents.len()).sum();
        all()
            .filter(|agent| !agent.subagents.is_empty())
            .map(|agent| {
                let mut running = agent.subagents.clone();
                if count > MANY_RUNNING {
                    for one in &mut running {
                        one.task.clear();
                        one.doing.clear();
                    }
                }
                (agent.name.clone(), running)
            })
            .collect()
    }

    /// Those that ended a short time ago.
    pub fn ended_subagents(&self, now: u64) -> BTreeMap<Label, Vec<EndedSubagent>> {
        let recent = |one: &&EndedSubagent| one.at.saturating_add(ENDED_MILLIS) > now;
        let all: BTreeMap<_, Vec<_>> = self
            .agents
            .iter()
            .map(|(_, agent)| {
                let ended = agent.ended.iter().filter(recent).cloned().collect();
                (agent.name.clone(), ended)
            })
            .filter(|(_, ended): &(_, Vec<_>)| !ended.is_empty())
            .collect();
        match all.values().map(Vec::len).sum::<usize>() > MANY_ENDED {
            true => BTreeMap::new(),
            false => all,
        }
    }

    /// By Claude session, for whoever looks at what they do.
    pub fn running_subagents(&self) -> Vec<(String, Vec<Subagent>)> {
        let all = self.agents.iter();
        all.filter(|(_, agent)| !agent.subagents.is_empty())
            .map(|(session, agent)| (session.clone(), agent.subagents.clone()))
            .collect()
    }

    /// Checks whom the Human means. The subagents that `known` says are there
    /// decide, or without that its machine does on arrival.
    pub fn name_subagent(
        &self,
        agent: &Address,
        id: &str,
        known: Option<(&[Subagent], &[EndedSubagent])>,
    ) -> Result<NamedSubagent, EngineError> {
        let machine = self.find_agent(agent)?;
        self.require_same_human(machine)?;
        let named = |kind: &str, task: &str| NamedSubagent {
            id: id.to_owned(),
            kind: kind.to_owned(),
            task: task.to_owned(),
        };
        let Some((running, ended)) = known else {
            return match is_id(id) {
                true => Ok(named("", "")),
                false => Err(EngineError::UnknownSubagent(id.into())),
            };
        };
        if let Some(one) = running.iter().find(|one| one.id == id) {
            return Ok(named(&one.kind, &one.task));
        }
        match ended.iter().find(|one| one.id == id) {
            Some(one) => Err(EngineError::SubagentEnded(named(&one.kind, &one.task))),
            None => Err(EngineError::UnknownSubagent(id.into())),
        }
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
