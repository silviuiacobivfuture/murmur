//! How agents on this machine get their names.

use std::path::Path;

use murmur_core::{
    Label, NameCheck, NameProblem, Named, is_humans, is_murmurs, is_reserved, is_routers, slug,
};
use murmur_proto::AgentStatus;

use super::{Agent, Agents, one_line};
use crate::EngineError;

const TITLE_CHARS: usize = 80;
const NAME_CHARS: usize = 40;

/// Which names of a role an agent may have.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Kept {
    leads: bool,
    routes: bool,
}

/// Turns free text into something usable in an address, if any of it is. Only
/// the lead or the router gets the name of its role, and nobody that of murmur or the
/// Human.
pub(super) fn usable(text: &str, kept: Kept) -> Option<String> {
    let mut name = slug(text);
    name.truncate(NAME_CHARS);
    name.truncate(name.trim_end_matches('-').len());
    let is_usable = !name.is_empty()
        && !is_murmurs(&name)
        && !is_humans(&name)
        && (kept.leads || !is_reserved(&name))
        && (kept.routes || !is_routers(&name));
    is_usable.then_some(name)
}

impl Agent {
    /// The name made from its title, else from its folder.
    fn own_name(&self, kept: Kept) -> String {
        let folder = Path::new(&self.folder).file_name().unwrap_or_default();
        let folder = folder.to_string_lossy();
        let name = usable(&self.title, kept).or_else(|| usable(&folder, kept));
        name.unwrap_or_else(|| "agent".into())
    }
}

impl Agents {
    pub(super) fn kept(&self, leads: bool) -> Kept {
        Kept {
            leads: leads && !self.routes,
            routes: leads && self.routes,
        }
    }

    /// Forgets those in other folders, and returns their names and folders.
    pub(crate) fn keep_those(&mut self, is_kept: impl Fn(&str) -> bool) -> Vec<(Label, String)> {
        let mut gone = Vec::new();
        self.by_session.retain(|_, agent| {
            let stays = is_kept(&agent.folder);
            if !stays {
                gone.push((agent.name.clone(), agent.folder.clone()));
            }
            stays
        });
        gone
    }

    /// Follows the Claude session's own name. Returns whether it changed. Whichever
    /// name the Human gave last counts. So a title that comes after the conversation
    /// got the chosen name is a new name, and one from before is only an old title.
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
        let agent = self.session(session)?;
        if agent.name.as_str() == title {
            agent.given = Some(agent.name.clone());
        }
        let was_given = agent.named_at_start || agent.given.as_ref() == Some(&agent.name);
        let is_kept = agent.chosen && !was_given;
        let is_kept = is_kept || agent.name.as_str() == title;
        let name = match usable(&title, self.kept(leads)).filter(|_| !is_kept) {
            Some(name) => Some(self.free_name(&name, session)?),
            None => None,
        };
        let agent = self.session(session)?;
        agent.title = title;
        if let Some(name) = name {
            agent.rename(name);
            agent.chosen = false;
            self.take_name(session);
        }
        Ok(true)
    }

    /// The name that a conversation must get, if the Human chose one that it does not
    /// have. It counts as given from now on.
    pub(crate) fn give_title(&mut self, session: &str) -> Result<Option<Label>, EngineError> {
        let agent = self.session(session)?;
        if !agent.chosen || agent.title == agent.name.as_str() {
            return Ok(None);
        }
        agent.given = Some(agent.name.clone());
        Ok(agent.given.clone())
    }

    /// Conversations without a running Claude that did not get their chosen name, and
    /// since when they are closed.
    pub(crate) fn closed_untitled(&self) -> Vec<(String, u64)> {
        let all = self.by_session.iter().filter(|(_, agent)| {
            agent.chosen
                && agent.status == AgentStatus::Offline
                && agent.title != agent.name.as_str()
                && agent.given.as_ref() != Some(&agent.name)
        });
        all.map(|(session, agent)| (session.clone(), agent.since))
            .collect()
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

    /// The name of this agent leads to no other one any more, also after this one left:
    /// what is still on its way to it is not for whoever was called that before.
    pub(super) fn take_name(&mut self, session: &str) {
        let Some(name) = self.by_session.get(session).map(|agent| agent.name.clone()) else {
            return;
        };
        for (other, agent) in &mut self.by_session {
            if other != session {
                agent.former.retain(|former| *former != name);
            }
        }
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
        let Kept { leads, routes } = self.kept(leads);
        let check = NameCheck::new(Named::Agent).taken(&names);
        let check = check.leads(leads).routes(routes);
        let Err(mut error) = check.check(name.as_str()) else {
            return Ok(());
        };
        // From before that name was kept.
        let has_it = |agent: &Agent| agent.name == *name;
        let is_kept = matches!(
            error.problem,
            NameProblem::Murmurs | NameProblem::Humans | NameProblem::Routers
        );
        if is_kept && self.by_session.get(session).is_some_and(has_it) {
            return Ok(());
        }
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
    pub(super) fn free_name(&self, base: &str, session: &str) -> Result<Label, EngineError> {
        murmur_core::free_name(base, |name| self.taken(name, session)).ok_or(EngineError::Internal)
    }

    /// Gives an agent the name that the Human chose, which its title does not
    /// change any more. `None`: the Claude's own name again.
    pub(crate) fn choose_name(
        &mut self,
        session: &str,
        name: Option<Label>,
        leads: bool,
    ) -> Result<(), EngineError> {
        let is_chosen = name.is_some();
        let name = match name {
            Some(name) => {
                self.check_name(session, &name, leads)?;
                name
            }
            None => {
                let kept = self.kept(leads);
                let own = self.session(session)?.own_name(kept);
                self.free_name(&own, session)?
            }
        };
        let agent = self.session(session)?;
        agent.chosen = is_chosen;
        agent.given = None;
        agent.named_at_start = false;
        agent.rename(name);
        self.take_name(session);
        Ok(())
    }

    /// Agents named like a lead, but for which `leads` says no.
    pub(crate) fn named_as_lead(&self, leads: impl Fn(&Label) -> bool) -> Vec<String> {
        let agents = self.by_session.iter();
        // In a room, one can have the name of the router from before it was kept.
        let is_role = |name: &str| is_reserved(name) || self.routes && is_routers(name);
        let wrong = agents.filter(|(_, agent)| is_role(agent.name.as_str()) && !leads(&agent.name));
        wrong.map(|(session, _)| session.clone()).collect()
    }

    /// Gives an agent that does not lead its last other name again, or one of its
    /// own.
    pub(crate) fn free_lead_name(&mut self, session: &str) -> Result<(), EngineError> {
        let agent = self.session(session)?;
        let former = agent.former.iter().rev();
        let former = former
            .map(ToString::to_string)
            .find(|name| !is_reserved(name) && !is_routers(name));
        let name = former.unwrap_or_else(|| agent.own_name(Kept::default()));
        let name = self.free_name(&name, session)?;
        let agent = self.session(session)?;
        agent.chosen = false;
        agent.rename(name);
        self.take_name(session);
        Ok(())
    }
}
