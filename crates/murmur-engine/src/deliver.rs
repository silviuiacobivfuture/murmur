//! Looks after the agents here and hands them their messages.

use std::path::Path;

use murmur_core::{Address, Label, MachineId, Policy};
use murmur_proto::{
    AgentInfo, AgentStatus, Answer, Delivery, EntryId, Event, Item, MAX_HOPS, Message, Sender,
};

use crate::{Engine, EngineError, agents::Answering, engine::MAX_TEXT};

/// Agents remembered for each other machine.
const MAX_REMOTE_AGENTS: usize = 1000;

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
            engine
                .agents
                .enable(claude_session, name, title, folder, now)?;
            while let Some(session) = engine.agents.surplus(claude_session) {
                engine.disable_agent(&session, now)?;
            }
            engine.save_agents()?;
            engine.follow_rename(claude_session, old, now)
        })
    }

    fn follow_rename(
        &mut self,
        claude_session: &str,
        old: Option<Address>,
        now: u64,
    ) -> Result<Address, EngineError> {
        let new = self.address(claude_session)?;
        if let Some(old) = old.filter(|old| old.agent != new.agent) {
            self.rename_in_teams(&old.agent, Some(&new.agent), now)?;
        }
        Ok(new)
    }

    /// Its unfinished messages are rejected, since no one is left to read them.
    pub fn disable_agent(&mut self, claude_session: &str, now: u64) -> Result<(), EngineError> {
        self.transact(now, |engine| {
            let name = engine.agents.session(claude_session)?.name.clone();
            engine.rename_in_teams(&name, None, now)?;
            for id in engine.open_for(claude_session) {
                engine.progress(id, Delivery::Rejected, now)?;
            }
            engine.agents.disable(claude_session);
            engine.save_agents()
        })
    }

    /// Unfinished messages for an agent here, under any of its names.
    fn open_for(&self, claude_session: &str) -> Vec<EntryId> {
        let own = self.id();
        self.messages
            .open()
            .filter(|(_, message, _)| {
                message.machine == own
                    && self.agents.session_of(&message.to.agent).as_deref() == Some(claude_session)
            })
            .map(|(id, ..)| id)
            .collect()
    }

    pub fn address(&mut self, claude_session: &str) -> Result<Address, EngineError> {
        Ok(Address {
            agent: self.agents.session(claude_session)?.name.clone(),
            machine: self.own_name()?,
        })
    }

    pub fn turn(
        &mut self,
        claude_session: &str,
        working: bool,
        by_user: bool,
        activity: Option<&str>,
        title: Option<&str>,
        now: u64,
    ) -> Result<(), EngineError> {
        self.transact(now, |engine| {
            let old = engine.address(claude_session)?;
            if engine.agents.retitle(claude_session, title)? {
                engine.save_agents()?;
                engine.follow_rename(claude_session, Some(old), now)?;
            }
            let agent = engine.agents.session(claude_session)?;
            let status = if working {
                AgentStatus::Working
            } else {
                AgentStatus::Idle
            };
            agent.set_status(status, now);
            if let Some(activity) = activity {
                agent.set_activity(activity);
            }
            if working {
                agent.answered = false;
            }
            if by_user {
                agent.hops = 0;
                // They are in the Claude session now, and see the answer there.
                agent.answering = None;
            }
            Ok(())
        })
    }

    /// Tells the user what an agent said at the end of a turn, if they wrote
    /// the message it works on. Returns whether it did. Later turns answer the
    /// same message, until the user or another agent starts something new.
    pub fn answer(
        &mut self,
        claude_session: &str,
        text: &str,
        now: u64,
    ) -> Result<bool, EngineError> {
        let agent = self.agents.session(claude_session)?;
        let Some(work) = agent.answering.clone().filter(|_| !agent.answered) else {
            return Ok(false);
        };
        if text.trim().is_empty() {
            return Ok(false);
        }
        let answer = Answer {
            from: agent.name.clone(),
            to: work.to,
            team: work.team,
            text: text[..text.floor_char_boundary(MAX_TEXT)].to_owned(),
        };
        self.transact(now, |engine| {
            engine.record(Event::Answer(answer), now)?;
            engine.agents.session(claude_session)?.answered = true;
            Ok(true)
        })
    }

    pub fn agent_offline(&mut self, claude_session: &str, now: u64) -> Result<(), EngineError> {
        let agent = self.agents.session(claude_session)?;
        agent.set_status(AgentStatus::Offline, now);
        Ok(())
    }

    pub fn agents(&self) -> Vec<AgentInfo> {
        self.agents.list()
    }

    /// The last known agents of another machine.
    pub fn agents_on(&self, machine: MachineId) -> Vec<AgentInfo> {
        self.remote_agents
            .get(&machine)
            .cloned()
            .unwrap_or_default()
    }

    /// Messages that have not reached `machine` yet.
    pub fn queued_for(&self, machine: MachineId) -> u32 {
        let waiting = self
            .messages
            .open()
            .filter(|(_, message, state)| message.machine == machine && *state == Delivery::Queued);
        u32::try_from(waiting.count()).unwrap_or(u32::MAX)
    }

    pub fn set_remote_agents(&mut self, machine: MachineId, mut agents: Vec<AgentInfo>) {
        if !self.members.is_removed(machine) {
            agents.truncate(MAX_REMOTE_AGENTS);
            self.remote_agents.insert(machine, agents);
        }
    }

    pub fn state(&self, message: EntryId) -> Option<Delivery> {
        self.messages.state(message)
    }

    /// Messages to hand to an agent. With `waking`, only those allowed to
    /// interrupt an idle agent. Call `delivered` once they are handed over.
    pub fn ready(&mut self, claude_session: &str, waking: bool) -> Result<Vec<Item>, EngineError> {
        self.agents.session(claude_session)?;
        let mut ids = self.open_for(claude_session);
        ids.retain(|id| match self.state(*id) {
            Some(Delivery::Ready) => true,
            Some(Delivery::Received) => !waking,
            _ => false,
        });
        self.items(ids)
    }

    pub fn delivered(
        &mut self,
        claude_session: &str,
        messages: &[EntryId],
        now: u64,
    ) -> Result<(), EngineError> {
        self.transact(now, |engine| {
            let own = engine.id();
            let since = engine.versions().seen(own);
            let mut answering = engine.agents.session(claude_session)?.answering.clone();
            for id in messages {
                let Some(hops) = engine.messages.unfinished_hops(*id, own) else {
                    continue;
                };
                if let Some(message) = engine.messages.open_message(*id) {
                    let is_reply = |work: &Answering| {
                        let asked = message.reply_to;
                        asked.is_some_and(|id| id.author == own && id.sequence > work.since)
                    };
                    if message.from == Sender::User {
                        answering = Some(Answering {
                            to: *id,
                            team: message.team.clone(),
                            since,
                        });
                    } else if !answering.as_ref().is_some_and(is_reply) {
                        // Another agent started something new.
                        answering = None;
                    }
                }
                let agent = engine.agents.session(claude_session)?;
                agent.hops = agent.hops.max(hops.saturating_add(1));
                engine.progress(*id, Delivery::Delivered, now)?;
            }
            engine.agents.session(claude_session)?.answering = answering;
            Ok(())
        })
    }

    /// Applies policy to messages that have just reached this machine, and
    /// answers given on other machines.
    pub(crate) fn route_arrivals(&mut self, now: u64) -> Result<(), EngineError> {
        self.refresh(now)?;
        let own = self.id();
        if !self.members.contains(own) {
            return Ok(());
        }
        let mut answered = Vec::new();
        let mut arrived = Vec::new();
        for (id, message, state) in self.messages.open() {
            if message.machine != own {
                continue;
            }
            match state {
                Delivery::Queued => arrived.push((id, message.clone())),
                Delivery::AwaitingApproval => {
                    answered.extend(self.messages.decision(id).map(|allow| (id, allow)));
                }
                _ => {}
            }
        }
        for (id, allow) in answered {
            self.settle(id, allow, now)?;
        }
        for (id, message) in arrived {
            let state = self.route(&message, now);
            self.progress(id, state, now)?;
        }
        Ok(())
    }

    fn route(&mut self, message: &Message, now: u64) -> Delivery {
        let machine_policy = self.agents.machine_policy;
        let Some(agent) = self.agents.addressed(&message.to.agent) else {
            return Delivery::Rejected;
        };
        let policy = Policy::resolve(agent.policy, machine_policy).policy;
        let accepted = match policy {
            Policy::Block => return Delivery::Rejected,
            Policy::Inbox => Delivery::Received,
            Policy::Ask | Policy::Auto => Delivery::Ready,
        };
        // Agents that answer each other must stop some time, also when they
        // only read their messages between turns.
        let is_free = message.from == Sender::User
            || (policy != Policy::Ask && message.hops < MAX_HOPS && agent.within_rate(now));
        if is_free {
            accepted
        } else {
            Delivery::AwaitingApproval
        }
    }

    /// Carries out the user's answer. Allowing a message does not let it wake
    /// an agent whose messages only go to its inbox.
    pub(crate) fn settle(
        &mut self,
        message: EntryId,
        allow: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let machine_policy = self.agents.machine_policy;
        let to = self.messages.open_message(message);
        let to = to.map(|message| message.to.agent.clone());
        let agent = to.and_then(|name| self.agents.addressed(&name));
        let state = match agent {
            Some(agent) if allow => match Policy::resolve(agent.policy, machine_policy).policy {
                Policy::Inbox => Delivery::Received,
                _ => Delivery::Ready,
            },
            _ => Delivery::Rejected,
        };
        self.progress(message, state, now)
    }

    pub(crate) fn progress(
        &mut self,
        message: EntryId,
        state: Delivery,
        now: u64,
    ) -> Result<(), EngineError> {
        self.record(Event::Progress { message, state }, now)?;
        Ok(())
    }

    /// Reads messages for display, oldest first.
    pub(crate) fn items(&self, ids: Vec<EntryId>) -> Result<Vec<Item>, EngineError> {
        let mut items = Vec::with_capacity(ids.len());
        for id in ids {
            let shown = self.store.shown(id.author, id.sequence)?;
            items.extend(shown.and_then(|shown| self.item(&shown)));
        }
        items.sort_by_key(|item| (item.timestamp, item.id));
        Ok(items)
    }
}
