//! Agents on this machine come, go and get other names. Everything that is about them
//! follows, in the same transaction.

use std::path::Path;

use murmur_core::{Address, Label, NameCheck, NameError, Named};
use murmur_proto::{AgentRef, Delivery, EntryId, Event, LeadGone};

use crate::{Engine, EngineError};

impl Engine {
    pub fn enable_agent(
        &mut self,
        claude_session: &str,
        name: Option<Label>,
        title: Option<&str>,
        folder: &Path,
        now: u64,
    ) -> Result<Address, EngineError> {
        self.transact(now, |engine| {
            let old = engine.address(claude_session).ok();
            engine.release_lead();
            let leads = engine.may_be_called_lead(old.as_ref().map(|old| &old.agent));
            engine
                .agents
                .enable(claude_session, name, title, folder, leads, now)?;
            while let Some(session) = engine.agents.surplus(claude_session) {
                engine.disable_agent(&session, now)?;
            }
            engine.save_agents()?;
            let before = old.as_ref().map(|old| old.agent.clone());
            let address = engine.follow_rename(claude_session, old, now)?;
            engine.free_names(now)?;
            if before.is_none() {
                engine.follow_lead(None, &address.agent, now)?;
            }
            Ok(address)
        })
    }

    /// Enables a Claude that murmur started to lead, and gives it the role, whoever had it.
    /// Both happen or none, so nobody else is ever called lead. For a room without a lead,
    /// and for the router.
    pub fn enable_lead(
        &mut self,
        claude_session: &str,
        title: &str,
        folder: &Path,
        now: u64,
    ) -> Result<Address, EngineError> {
        self.transact(now, |engine| {
            engine.require_owner()?;
            engine.release_lead();
            engine
                .agents
                .enable(claude_session, None, Some(title), folder, true, now)?;
            engine.save_agents()?;
            engine.free_names(now)?;
            engine.lead_first(claude_session, true, now)
        })
    }

    /// As `enable_lead`, by murmur itself, because the one of `replaces` cannot lead, or nobody did.
    pub fn start_lead(
        &mut self,
        claude_session: &str,
        title: &str,
        folder: &Path,
        (replaces, why): (EntryId, LeadGone),
        now: u64,
    ) -> Result<Address, EngineError> {
        self.transact(now, |engine| {
            engine.require_owner()?;
            engine
                .agents
                .enable(claude_session, None, Some(title), folder, true, now)?;
            engine.save_agents()?;
            engine.free_names(now)?;
            engine.take_lead(claude_session, replaces, why, true, now)
        })
    }

    /// A name whose former agent has another one now can go to somebody new. What is
    /// said about it from then on is not about the former one.
    fn free_names(&mut self, now: u64) -> Result<(), EngineError> {
        let machine = self.id();
        let names = self.agents().into_iter().map(|info| info.name);
        let reused = names.filter(|name| {
            let agent = AgentRef {
                machine,
                agent: name.clone(),
            };
            let state = self.room_state();
            state.renamed.contains_key(&agent) && !state.knows(&agent)
        });
        for agent in reused.collect::<Vec<_>>() {
            self.record_for_room(Event::AgentDismissed { machine, agent }, now)?;
        }
        Ok(())
    }

    pub(crate) fn follow_rename(
        &mut self,
        claude_session: &str,
        old: Option<Address>,
        now: u64,
    ) -> Result<Address, EngineError> {
        let new = self.address(claude_session)?;
        if let Some(old) = old.filter(|old| old.agent != new.agent) {
            let chosen = self.agents.session(claude_session)?.chosen;
            let event = Event::AgentRenamed {
                from: old.agent.clone(),
                to: new.agent.clone(),
                chosen,
            };
            self.record_for_room(event, now)?;
            self.follow_lead(Some(&old.agent), &new.agent, now)?;
        }
        Ok(new)
    }

    /// The Human began a new conversation in the Claude of an agent. It stays the same agent:
    /// its name, its roles, its tasks, its settings and the messages for it go with it.
    pub fn carry_agent(&mut self, from: &str, to: &str, now: u64) -> Result<(), EngineError> {
        self.transact(now, |engine| {
            engine.agents.carry(from, to, now)?;
            engine.carry_tasks(from, to)?;
            engine.save_agents()
        })
    }

    /// Its unfinished messages are rejected, since no one is left to read them.
    pub fn disable_agent(&mut self, claude_session: &str, now: u64) -> Result<(), EngineError> {
        self.transact(now, |engine| {
            let name = engine.agents.session(claude_session)?.name.clone();
            let own = engine.agents.policy_of(&name);
            let agent = AgentRef {
                machine: engine.id(),
                agent: name.clone(),
            };
            let room = engine.room_state().strictest_for(&agent);
            let strictest = match (own, room) {
                (Some(own), Some(room)) => Some(own.stricter(room)),
                (own, room) => own.or(room),
            };
            // So that nobody who gets this name later has its roles, project or settings.
            let event = Event::AgentDismissed {
                machine: agent.machine,
                agent: agent.agent,
            };
            engine.record_for_room(event, now)?;
            for id in engine.open_for(claude_session) {
                engine.progress(id, Delivery::Rejected, now)?;
            }
            engine.reserve_lead(claude_session, &name);
            engine.agents.disable(claude_session, strictest);
            engine.route_asides(now)?;
            engine.save_agents()
        })
    }

    /// Gives an agent on any machine of this Human another name, or with `None` the
    /// name of its Claude again. A machine that is away does it when it is back.
    pub fn rename_agent(
        &mut self,
        agent: &Address,
        name: Option<Label>,
        now: u64,
    ) -> Result<(), EngineError> {
        let machine = self.require_machine(&agent.machine)?;
        if !self.is_same_human(machine) {
            return Err(NameError::not_yours(Named::Agent, agent.agent.as_str()).into());
        }
        self.require_agent(agent)?;
        if machine == self.id() {
            return self.apply_name(&agent.agent, name, now);
        }
        let one = AgentRef {
            machine,
            agent: agent.agent.clone(),
        };
        if let Some(name) = &name {
            self.check_remote_name(&one, name)?;
        }
        let event = Event::AgentNamed {
            machine,
            agent: one.agent,
            name,
        };
        self.record_for_room(event, now)?;
        Ok(())
    }

    pub(crate) fn apply_name(
        &mut self,
        agent: &Label,
        name: Option<Label>,
        now: u64,
    ) -> Result<(), EngineError> {
        if let Some(name) = name.as_ref().filter(|name| *name == agent) {
            let check = NameCheck::new(Named::Agent).now(agent).leads(true);
            check.check(name.as_str())?;
        }
        let session = self
            .agents
            .session_of(agent)
            .ok_or(EngineError::NotEnabled)?;
        self.transact(now, |engine| {
            let old = engine.address(&session)?;
            engine.release_lead();
            let leads = engine.may_be_called_lead(Some(&old.agent));
            engine.agents.choose_name(&session, name, leads)?;
            engine.save_agents()?;
            engine.follow_rename(&session, Some(old), now)?;
            Ok(())
        })
    }

    /// The name that the conversation of an agent must get now. `None`: as it is.
    pub fn give_title(&mut self, session: &str, now: u64) -> Result<Option<Label>, EngineError> {
        self.transact(now, |engine| {
            let given = engine.agents.give_title(session)?;
            if given.is_some() {
                engine.save_agents()?;
            }
            Ok(given)
        })
    }

    /// Closed conversations that did not get their chosen name yet, and since when they
    /// are closed.
    pub fn closed_untitled(&self) -> Vec<(String, u64)> {
        self.agents.closed_untitled()
    }

    /// Where an agent went that had this name, to say so to whoever still uses it.
    pub fn renamed_to(&self, agent: &Address) -> Option<Address> {
        let old = AgentRef {
            machine: self.members.find(&agent.machine)?,
            agent: agent.agent.clone(),
        };
        self.address_of(&self.room_state().new_name(&old)?)
    }

    /// Only the lead may be called lead. An agent here that lost the role, or got the
    /// name from murmur 0.3, gets its former one.
    pub(crate) fn free_lead_names(&mut self, now: u64) -> Result<(), EngineError> {
        self.free_names(now)?;
        // Before somebody was chosen, it could be this one.
        if self.last_lead().is_none() {
            return Ok(());
        }
        let wrong = self
            .agents
            .named_as_lead(|name| self.may_be_called_lead(Some(name)));
        for session in wrong {
            self.transact(now, |engine| {
                let old = engine.address(&session)?;
                engine.agents.free_lead_name(&session)?;
                engine.save_agents()?;
                let new = engine.follow_rename(&session, Some(old.clone()), now)?;
                engine.freed.push((old.agent, new.agent));
                Ok(())
            })?;
        }
        Ok(())
    }

    /// The agents that lost the name of the lead since the last call: their old and
    /// their new name.
    pub fn take_freed_names(&mut self) -> Vec<(Label, Label)> {
        std::mem::take(&mut self.freed)
    }
}
