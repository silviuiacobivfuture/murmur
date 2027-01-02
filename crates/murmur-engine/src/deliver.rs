//! Looks after the agents here and hands them their messages.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId, Policy, Resolved};
use murmur_proto::{
    AgentInfo, AgentRef, AgentStatus, Answer, Delivery, EntryId, Event, Item, MAX_HOPS, Message,
    Sender,
};

use crate::{Engine, EngineError, engine::MAX_TEXT};

/// Agents remembered for each other machine.
const MAX_REMOTE_AGENTS: usize = 1000;

impl Engine {
    /// Unfinished messages for an agent here, under any of its names.
    pub(crate) fn open_for(&self, claude_session: &str) -> Vec<EntryId> {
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
            engine.release_lead();
            let leads = engine.may_be_called_lead(Some(&old.agent));
            if engine.agents.retitle(claude_session, title, leads)? {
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
                agent.task = None;
            }
            Ok(())
        })
    }

    /// Tells the Human what an agent said at the end of a turn, if they wrote
    /// the message it works on. Returns whether it did. Later turns answer the
    /// same message, until the Human or another agent starts something new.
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
            group: work.group,
            text: text[..text.floor_char_boundary(MAX_TEXT)].to_owned(),
        };
        self.transact(now, |engine| {
            let is_own = engine.is_same_human(answer.to.author);
            engine.record(Event::Answer(answer), now)?;
            let agent = engine.agents.session(claude_session)?;
            agent.answered = true;
            if !is_own {
                // Another Human gets an answer, but no view of what follows.
                agent.answering = None;
            }
            Ok(true)
        })
    }

    pub fn agent_offline(&mut self, claude_session: &str, now: u64) -> Result<(), EngineError> {
        let agent = self.agents.session(claude_session)?;
        agent.set_status(AgentStatus::Offline, now);
        if !agent.end_subagents(now) {
            return Ok(());
        }
        self.transact(now, |engine| {
            engine.save_agents()?;
            engine.route_asides(now)
        })
    }

    /// How an agent here is, and since when.
    pub fn agent_state(&self, claude_session: &str) -> Result<(AgentStatus, u64), EngineError> {
        let mut agents = self.agents.iter();
        let found = agents.find(|(session, _)| *session == claude_session);
        let (_, agent) = found.ok_or(EngineError::NotEnabled)?;
        Ok((agent.status, agent.since))
    }

    /// What applies to agents here without a policy of their own.
    pub fn machine_policy(&self) -> Resolved {
        Policy::resolve(None, self.agents.machine_policy)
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

    /// How many messages have not reached each machine yet. One without any is left out.
    pub fn queued(&self) -> BTreeMap<MachineId, u32> {
        let mut queued = BTreeMap::new();
        for (_, message, state) in self.messages.all_open() {
            if state == Delivery::Queued {
                let count: &mut u32 = queued.entry(message.machine).or_default();
                *count = count.saturating_add(1);
            }
        }
        queued
    }

    pub fn set_remote_agents(&mut self, machine: MachineId, mut agents: Vec<AgentInfo>) {
        if !self.members.is_removed(machine) {
            agents.truncate(MAX_REMOTE_AGENTS);
            self.agents.hold_hues(machine, &mut agents);
            self.remote_agents.insert(machine, agents);
        }
    }

    /// Its colours come apart from its agents.
    pub fn set_remote_hues(&mut self, machine: MachineId, hues: &BTreeMap<Label, u8>) {
        if let Some(agents) = self.remote_agents.get_mut(&machine) {
            for agent in &mut *agents {
                agent.hue = hues.get(&agent.name).copied();
            }
            self.agents.hold_hues(machine, agents);
        }
    }

    /// The colour of each agent here.
    pub fn hues(&self) -> BTreeMap<Label, u8> {
        let all = self.agents().into_iter();
        all.filter_map(|agent| Some((agent.name, agent.hue?)))
            .collect()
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
        ids.retain(|id| {
            let message = self.messages.open_message(*id);
            message.is_some_and(|message| self.is_timely(message))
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
            let agent = engine.agents.session(claude_session)?;
            let mut work = (agent.answering.clone(), agent.task);
            let mut told = Vec::new();
            for id in messages {
                if engine.messages.is_aside(*id) {
                    engine.progress(*id, Delivery::Delivered, now)?;
                    continue;
                }
                let Some(hops) = engine.messages.unfinished_hops(*id, own) else {
                    continue;
                };
                if let Some(message) = engine.messages.open_message(*id) {
                    told.extend(message.reply_to);
                    work = engine.work_after(work, *id, message, since);
                }
                let agent = engine.agents.session(claude_session)?;
                agent.hops = agent.hops.max(hops.saturating_add(1));
                engine.progress(*id, Delivery::Delivered, now)?;
            }
            let agent = engine.agents.session(claude_session)?;
            (agent.answering, agent.task) = work;
            engine.begin_told(claude_session, &told, now)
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
        self.free_lead_names(now)?;
        // Before a message arrives that only a rule from before lets pass.
        self.end_rules(now)?;
        let mut answered = Vec::new();
        let mut arrived = Vec::new();
        for (id, message, state) in self.messages.open() {
            if message.machine != own {
                continue;
            }
            match state {
                Delivery::Queued if self.may_route(id.author) => {
                    arrived.push((id, message.clone()))
                }
                Delivery::AwaitingApproval => {
                    answered.extend(self.decision(id).map(|allow| (id, allow)));
                }
                _ => {}
            }
        }
        for (id, allow) in answered {
            self.settle(id, allow, now)?;
        }
        for (id, message) in arrived {
            let state = self.route(id, &message, now);
            self.progress(id, state, now)?;
        }
        for id in self.allowed_late() {
            self.settle(id, true, now)?;
        }
        self.route_asides(now)
    }

    /// What is set for a message to an agent here. `None` if there is no such agent.
    pub(crate) fn policy_for(&self, id: EntryId, message: &Message) -> Option<Policy> {
        let to = AgentRef {
            machine: self.id(),
            agent: self.agents.present_name(&message.to.agent)?,
        };
        let from = match &message.from {
            Sender::Agent(name) => AgentRef {
                machine: id.author,
                agent: name.clone(),
            },
            // What the room says is about agents.
            Sender::User => {
                let own = self.agents.policy_of(&to.agent);
                return Some(Policy::resolve(own, self.agents.machine_policy).policy);
            }
        };
        Some(self.verdict(&from, &to).policy)
    }

    fn route(&mut self, id: EntryId, message: &Message, now: u64) -> Delivery {
        let is_allowed = self.is_part_of_task(id, message);
        let is_own = self.is_same_human(id.author);
        let Some(policy) = self.policy_for(id, message) else {
            return Delivery::Rejected;
        };
        let Some(agent) = self.agents.addressed(&message.to.agent) else {
            return Delivery::Rejected;
        };
        let accepted = match policy {
            Policy::Block => return Delivery::Rejected,
            Policy::Inbox => Delivery::Received,
            Policy::Ask | Policy::Auto => Delivery::Ready,
        };
        // Agents that answer each other must stop some time, also when they
        // only read their messages between turns.
        let is_free = (message.from == Sender::User && is_own)
            || ((policy != Policy::Ask || is_allowed)
                && message.hops < MAX_HOPS
                && agent.within_rate(now));
        if is_free {
            accepted
        } else {
            Delivery::AwaitingApproval
        }
    }

    /// Carries out the Human's answer. Allowing a message does not let it wake
    /// an agent whose messages only go to its inbox.
    pub(crate) fn settle(
        &mut self,
        message: EntryId,
        allow: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let open = self.messages.open_message(message);
        let policy = open.and_then(|open| self.policy_for(message, open));
        let state = match policy {
            Some(Policy::Inbox) if allow => Delivery::Received,
            Some(_) if allow => Delivery::Ready,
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
