//! Claude instances on this machine that joined the room.

use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
};

use murmur_core::{Label, NameCheck, NameProblem, Named, Policy, is_reserved, slug};
use murmur_proto::{AgentInfo, AgentStatus, EntryId, Subagent};
use serde::{Deserialize, Serialize};

use crate::EngineError;

const RATE_WINDOW_MILLIS: u64 = 60_000;
/// Messages from other agents per window before a Human must approve.
const RATE_LIMIT: usize = 30;
const ACTIVITY_CHARS: usize = 160;
const TITLE_CHARS: usize = 80;
const NAME_CHARS: usize = 40;
const FORMER_NAMES: usize = 8;
/// Beyond this, those that have been away longest are forgotten.
const MAX_AGENTS: usize = 500;

/// The Human's message that an agent works on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answering {
    pub to: EntryId,
    /// Set if the message went to a whole team.
    pub team: Option<Label>,
    /// The last entry this machine had written then. A reply to a later message
    /// of the agent is part of the same work.
    pub since: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Agent {
    pub(crate) name: Label,
    #[serde(default)]
    title: String,
    /// Earlier names, so that messages already on their way still arrive.
    #[serde(default)]
    former: Vec<Label>,
    pub(crate) policy: Option<Policy>,
    folder: String,
    /// When it was last enabled.
    #[serde(default)]
    enabled: u64,
    #[serde(skip, default = "offline")]
    pub(crate) status: AgentStatus,
    #[serde(skip)]
    activity: String,
    #[serde(skip)]
    pub(crate) since: u64,
    /// Hop count for the next message it sends.
    #[serde(skip)]
    pub(crate) hops: u8,
    #[serde(skip)]
    arrivals: VecDeque<u64>,
    #[serde(skip)]
    pub(crate) answering: Option<Answering>,
    /// The Human's message that led to its work, also through other agents.
    #[serde(skip)]
    pub(crate) task: Option<EntryId>,
    /// Two hooks report the end of a turn, and its answer counts once.
    #[serde(skip)]
    pub(crate) answered: bool,
    #[serde(skip)]
    pub(crate) subagents: Vec<Subagent>,
}

fn offline() -> AgentStatus {
    AgentStatus::Offline
}

impl Agent {
    pub(crate) fn set_status(&mut self, status: AgentStatus, now: u64) {
        if self.status != status {
            self.status = status;
            self.since = now;
            if status == AgentStatus::Offline {
                self.subagents.clear();
            }
        }
    }

    pub(crate) fn set_activity(&mut self, text: &str) {
        self.activity = one_line(text, ACTIVITY_CHARS);
    }

    fn rename(&mut self, name: Label) {
        if self.name != name {
            let old = std::mem::replace(&mut self.name, name);
            self.former
                .retain(|former| *former != old && *former != self.name);
            self.former.push(old);
            if self.former.len() > FORMER_NAMES {
                self.former.remove(0);
            }
        }
    }

    /// Counts an arrival. Returns false if there were too many recently.
    pub(crate) fn within_rate(&mut self, now: u64) -> bool {
        let start = now.saturating_sub(RATE_WINDOW_MILLIS);
        self.arrivals.retain(|&at| at > start);
        if self.arrivals.len() >= RATE_LIMIT {
            return false;
        }
        self.arrivals.push_back(now);
        true
    }
}

/// The first line with content, without control characters.
pub(crate) fn one_line(text: &str, limit: usize) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    line.unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

/// Turns free text into something usable in an address, if any of it is. Only
/// the lead gets the name of its role.
fn usable(text: &str, leads: bool) -> Option<String> {
    let mut name = slug(text);
    name.truncate(NAME_CHARS);
    name.truncate(name.trim_end_matches('-').len());
    let is_usable = !name.is_empty() && (leads || !is_reserved(&name));
    is_usable.then_some(name)
}

/// Keyed by Claude session ID, so a resumed instance is the same agent.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Agents {
    pub(crate) machine_policy: Option<Policy>,
    /// The name of a lead that was removed here, and its Claude
    /// session, which alone may have it again.
    #[serde(default)]
    pub(crate) reserved: Option<(Label, String)>,
    by_session: BTreeMap<String, Agent>,
}

impl Agents {
    /// Adds an agent, or updates it. Its name is the one given, else the one it
    /// has, else one made from its title or folder. `leads`: it is the lead, or
    /// is about to be, so that it may be called that.
    pub(crate) fn enable(
        &mut self,
        session: &str,
        name: Option<Label>,
        title: Option<&str>,
        folder: &Path,
        leads: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        if let Some(name) = &name {
            self.check_name(session, name, leads)?;
        }
        if !self.by_session.contains_key(session) {
            let folder_name = folder.file_name().unwrap_or_default().to_string_lossy();
            let title = title.and_then(|title| usable(title, leads));
            let source = title.or_else(|| usable(&folder_name, leads));
            let agent = Agent {
                name: self.free_name(source.as_deref().unwrap_or("agent"), session)?,
                title: String::new(),
                former: Vec::new(),
                policy: None,
                folder: String::new(),
                enabled: now,
                status: AgentStatus::Offline,
                activity: String::new(),
                since: now,
                hops: 0,
                arrivals: VecDeque::new(),
                answering: None,
                task: None,
                answered: false,
                subagents: Vec::new(),
            };
            self.by_session.insert(session.to_owned(), agent);
        }
        self.retitle(session, title, leads)?;
        let agent = self.session(session)?;
        agent.folder = folder.to_string_lossy().into_owned();
        agent.enabled = now;
        agent.set_status(AgentStatus::Working, now);
        if let Some(name) = name {
            agent.rename(name);
        }
        Ok(())
    }

    /// Follows the Claude session's own name. Returns whether it changed.
    pub(crate) fn retitle(
        &mut self,
        session: &str,
        title: Option<&str>,
        leads: bool,
    ) -> Result<bool, EngineError> {
        let title = one_line(title.unwrap_or_default(), TITLE_CHARS);
        if title.is_empty() || self.session(session)?.title == title {
            return Ok(false);
        }
        let name = match usable(&title, leads) {
            Some(name) => Some(self.free_name(&name, session)?),
            None => None,
        };
        let agent = self.session(session)?;
        agent.title = title;
        if let Some(name) = name {
            agent.rename(name);
        }
        Ok(true)
    }

    /// Takes over what is not stored from `before`.
    pub(crate) fn resume(&mut self, before: &Self) {
        for (session, agent) in &mut self.by_session {
            if let Some(before) = before.by_session.get(session) {
                agent.status = before.status;
                agent.activity.clone_from(&before.activity);
                agent.since = before.since;
                agent.hops = before.hops;
                agent.arrivals.clone_from(&before.arrivals);
                agent.answering.clone_from(&before.answering);
                agent.task = before.task;
                agent.answered = before.answered;
                agent.subagents.clone_from(&before.subagents);
            }
        }
    }

    /// The agent to forget if there are too many, but never `keep`.
    pub(crate) fn surplus(&self, keep: &str) -> Option<String> {
        if self.by_session.len() <= MAX_AGENTS {
            return None;
        }
        let away = self
            .by_session
            .iter()
            .filter(|(session, agent)| *session != keep && agent.status == AgentStatus::Offline);
        away.min_by_key(|(_, agent)| agent.enabled)
            .map(|(session, _)| session.clone())
    }

    pub(crate) fn disable(&mut self, session: &str) {
        self.by_session.remove(session);
    }

    pub(crate) fn session(&mut self, session: &str) -> Result<&mut Agent, EngineError> {
        self.by_session
            .get_mut(session)
            .ok_or(EngineError::NotEnabled)
    }

    pub(crate) fn named(&mut self, name: &Label) -> Option<&mut Agent> {
        self.by_session.values_mut().find(|a| a.name == *name)
    }

    /// Finds the agent a message is for. A current name wins over a former one.
    pub(crate) fn addressed(&mut self, name: &Label) -> Option<&mut Agent> {
        let session = self.session_of(name)?;
        self.by_session.get_mut(&session)
    }

    pub(crate) fn session_of(&self, name: &Label) -> Option<String> {
        let mut agents = self.by_session.iter();
        let current = agents.clone().find(|(_, agent)| agent.name == *name);
        current
            .or_else(|| agents.find(|(_, agent)| agent.former.contains(name)))
            .map(|(session, _)| session.clone())
    }

    /// The present and the former names of an agent, without those that belong
    /// to another one now.
    pub(crate) fn names(&self, session: &str) -> Vec<Label> {
        let agent = self.by_session.get(session);
        let names = agent.map(|agent| agent.former.iter().chain([&agent.name]));
        let names = names.into_iter().flatten().cloned();
        names
            .filter(|name| self.session_of(name).as_deref() == Some(session))
            .collect()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &Agent)> {
        self.by_session.iter()
    }

    pub(crate) fn list(&self) -> Vec<AgentInfo> {
        let mut list: Vec<_> = self
            .by_session
            .values()
            .map(|agent| AgentInfo {
                name: agent.name.clone(),
                title: agent.title.clone(),
                status: agent.status,
                policy: Policy::resolve(agent.policy, self.machine_policy),
                folder: agent.folder.clone(),
                activity: agent.activity.clone(),
                since: agent.since,
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    fn taken(&self, name: &Label, session: &str) -> bool {
        let is_reserved = |(held, by): &(Label, String)| held == name && by != session;
        self.reserved.as_ref().is_some_and(is_reserved)
            || self
                .by_session
                .iter()
                .any(|(other, agent)| other != session && agent.name == *name)
    }

    /// The one check of a name that somebody chose for an agent here.
    pub(crate) fn check_name(
        &self,
        session: &str,
        name: &Label,
        leads: bool,
    ) -> Result<(), EngineError> {
        let held = self.reserved.iter().filter(|(_, by)| by != session);
        let others = self
            .by_session
            .iter()
            .filter(|(other, _)| *other != session);
        let mut names: Vec<_> = others
            .clone()
            .map(|(_, agent)| agent.name.clone())
            .collect();
        names.extend(held.map(|(name, _)| name.clone()));
        let check = NameCheck::new(Named::Agent).taken(&names).leads(leads);
        let Err(mut error) = check.check(name.as_str()) else {
            return Ok(());
        };
        if let NameProblem::Taken(by) = &mut error.problem {
            let mut holder = others.filter(|(_, agent)| agent.name == *name);
            let folder = holder.next().map(|(_, agent)| agent.folder.as_str());
            *by = folder
                .filter(|folder| !folder.is_empty())
                .map(|folder| format!("The Claude in {folder}"));
        }
        Err(error.into())
    }

    /// Adds a number if another agent has the name.
    fn free_name(&self, base: &str, session: &str) -> Result<Label, EngineError> {
        murmur_core::free_name(base, |name| self.taken(name, session)).ok_or(EngineError::Internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_folders_and_never_clash() {
        let mut agents = Agents::default();
        let mut enable = |session: &str, folder: &str| {
            let folder = Path::new(folder);
            agents
                .enable(session, None, None, folder, false, 0)
                .unwrap();
            agents.session(session).unwrap().name.to_string()
        };
        assert_eq!(enable("1", "/src/My App"), "my-app");
        assert_eq!(enable("2", "/other/my_app"), "my-app-2");
        assert_eq!(enable("3", "/"), "agent");
        assert_eq!(enable("4", "/日本"), "agent-2");
        assert_eq!(enable("1", "/src/My App"), "my-app");
        assert_eq!(enable("5", "/src/lead"), "agent-3");
        assert_eq!(enable("6", "/Orchestrator"), "agent-4");
        assert_eq!(enable("7", "/leader"), "leader");
    }

    #[test]
    fn activity_is_one_short_printable_line() {
        let mut agents = Agents::default();
        agents
            .enable("1", None, None, Path::new("/x"), false, 0)
            .unwrap();
        let agent = agents.session("1").unwrap();
        agent.set_activity(&format!("\n  \u{1b}[31mFixing {}\nmore", "é".repeat(500)));
        assert!(agent.activity.starts_with("[31mFixing"));
        assert_eq!(agent.activity.chars().count(), ACTIVITY_CHARS);
    }
}
