//! What a Human lets other people do with their agents in this room.
//!
//! The word of each Human counts for their own agents only. Nothing here changes who
//! is who: a guest stays a guest, and all that they do is done by a machine of the
//! Human who gave the access, after `Engine::guest_verdict`.

mod acts;
mod kept;

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{
    AgentRef, Author, Change, EntryId, Event, GuestAct, GuestAgent, GuestView, GuestWish, Item,
    Packed, Sender, Share, ShareLevel, ShareRefusal, ShareVerdict,
};

use crate::{Engine, EngineError};

/// Entries of a page of the history.
const GUEST_PAGE: usize = 50;

use kept::Human;
pub(crate) use kept::Shares;

impl Engine {
    /// Gives a person in this room access to agents of this Human, or changes it.
    /// `None` ends it. Who the Human is, and that they want it, is for the caller.
    pub fn share(
        &mut self,
        with: Human,
        share: Option<Share>,
        now: u64,
    ) -> Result<(), EngineError> {
        let own = self.human_of(self.id());
        let held = self.shares.given.get(&(own, with));
        if share.is_none() && held.is_none_or(|(_, held)| held.is_none()) {
            return Ok(());
        }
        if let Some(share) = &share {
            let is_here = self
                .machines()
                .iter()
                .any(|(id, _)| self.human_of(*id) == with);
            if !is_here || own == with {
                return Err(EngineError::NoSuchGuest);
            }
            for machine in &share.machines {
                self.require_same_human(*machine)?;
            }
        }
        let replaced = held.map(|(at, _)| at.0);
        let share = share.map(|share| Packed::new(&share)).transpose();
        let share = share.map_err(|_| EngineError::Internal)?;
        self.record_over(replaced, Event::Shared { with, share }, now)?;
        Ok(())
    }

    /// The name of the guest who wrote this, if it was one.
    pub(crate) fn guest_author(&self, id: EntryId) -> Option<String> {
        let who = self.shares.written.get(&id)?;
        let name = self.human_name(*who);
        Some(name.map_or_else(|| "Another person".into(), Into::into))
    }

    /// What a guest had done by the machines of this Human, newest first. One that this
    /// version cannot read has no act.
    pub fn done_by_guest(&self, who: Human) -> Vec<(Timestamp, MachineId, Option<GuestAct>)> {
        let all = self.shares.done.iter().rev();
        let own = all.filter(|(_, (by, guest, _))| *guest == who && self.is_same_human(*by));
        own.map(|((at, _), (by, _, act))| (*at, *by, act.read().ok()))
            .collect()
    }

    /// Whether a guest sees a message here that brings this file.
    pub(crate) fn guest_may_have(&self, hash: &[u8; 32], reader: MachineId, now: u64) -> bool {
        let lent = self.lent_to(reader, now);
        let has_lent = |id: EntryId| {
            let shown = self.store.shown(id.author, id.sequence).ok().flatten();
            let item = shown.and_then(|shown| self.item(&shown));
            item.is_some_and(|item| self.is_of_lent(&item, &lent))
        };
        let has_all = self.guest_share(reader, now).is_ok();
        (has_all || !lent.is_empty())
            && self.history.mentions(hash).any(|id| {
                // Whoever only names a file in a message of their own gets nothing by it.
                let is_here = self.messages.receiver(id) == Some(self.id());
                let is_by_agent = id.author == self.id() && self.messages.is_from_agent(id);
                self.is_same_human(id.author)
                    && (is_here || is_by_agent)
                    && (has_all || has_lent(id))
            })
    }

    /// What this Human gave and did not end. Some may have expired.
    pub fn shares_given(&self) -> Vec<(Human, Share)> {
        let own = self.human_of(self.id());
        let given = self.shares.given.iter().filter(|((by, _), _)| *by == own);
        given
            .filter_map(|((_, with), (_, share))| Some((*with, share.clone()?)))
            .collect()
    }

    /// What this Human got, and from whom.
    pub fn shares_got(&self) -> Vec<(Human, Share)> {
        let own = self.human_of(self.id());
        let got = self
            .shares
            .given
            .iter()
            .filter(|((_, with), _)| *with == own);
        got.filter_map(|((by, _), (_, share))| Some((*by, share.clone()?)))
            .collect()
    }

    /// The access of whoever the machine `asker` belongs to, to this machine.
    /// `asker` is the key of the connection, never something that was said on it.
    pub fn guest_share(&self, asker: MachineId, now: u64) -> Result<(Human, &Share), ShareRefusal> {
        let own = self.human_of(self.id());
        let guest = match self.members.human(asker) {
            Some(guest) if guest != own && self.members.contains(asker) => guest,
            _ => return Err(ShareRefusal::NoAccess),
        };
        let held = self.shares.given.get(&(own, guest));
        let share = held.and_then(|(_, share)| share.as_ref());
        let share = share.ok_or(ShareRefusal::NoAccess)?;
        share.may_look(self.id(), now)?;
        Ok((guest, share))
    }

    /// What a guest sees of this machine.
    pub fn guest_view(
        &self,
        asker: MachineId,
        before: Option<Timestamp>,
        now: u64,
    ) -> Result<Result<GuestView, ShareRefusal>, EngineError> {
        let lent = self.lent_to(asker, now);
        let share = match self.guest_share(asker, now) {
            Ok((_, share)) => Some(share),
            Err(refusal) if lent.is_empty() => return Ok(Err(refusal)),
            Err(_) => None,
        };
        // Without access to the machine, only what is lent is there.
        let is_seen = |item: &Item| share.is_some() || self.is_of_lent(item, &lent);
        let here = self.id();
        let agents = self.agents().into_iter();
        let agents = agents
            .filter(|agent| share.is_some() || lent.iter().any(|lent| lent.agent == agent.name));
        let agents = agents.map(|agent| GuestAgent {
            loan: lent
                .iter()
                .filter(|lent| lent.agent == agent.name)
                .map(|lent| lent.share.level)
                .max()
                .filter(|level| share.is_none_or(|share| *level > share.level)),
            name: agent.name,
            title: agent.title,
            status: agent.status,
            activity: agent.activity,
            since: agent.since,
        });
        let written_here = |mut items: Vec<Item>| {
            items.retain(|item| item.id.author == here && is_seen(item));
            items
        };
        let mut approvals = self.approvals();
        approvals.retain(|item| {
            matches!(&item.event, Event::Message(one) if one.machine == here) && is_seen(item)
        });
        let is_shown = |item: &Item| match &item.event {
            Event::Message(message) => {
                message.machine == here
                    || item.id.author == here && matches!(message.from, Sender::Agent(_))
            }
            Event::Answer(_) | Event::Question(_) => item.id.author == here,
            _ => false,
        };
        Ok(Ok(GuestView {
            machine: self.members.name(here).ok_or(EngineError::Internal)?,
            level: share.map_or_else(
                // Each agent says its own.
                || {
                    lent.iter()
                        .map(|lent| lent.share.level)
                        .max()
                        .unwrap_or_default()
                },
                |share| share.level,
            ),
            until: match share {
                Some(share) => share.until,
                None => lent
                    .iter()
                    .map(|lent| lent.share.until)
                    .max_by_key(|until| until.unwrap_or(u64::MAX))
                    .flatten(),
            },
            now,
            agents: agents.collect(),
            approvals,
            questions: written_here(self.questions()),
            dialogs: written_here(self.dialogs()),
            history: self.history_of(
                before,
                GUEST_PAGE,
                |_| true,
                |item| is_shown(item) && is_seen(item),
            )?,
        }))
    }

    /// Whether a guest may have this done here.
    pub fn guest_verdict(
        &self,
        asker: MachineId,
        act: &GuestAct,
        now: u64,
    ) -> Result<(Human, ShareVerdict), ShareRefusal> {
        let shared = self.guest_share(asker, now).and_then(|(guest, share)| {
            let verdict = self.verdict_of(guest, share, act, now)?;
            Ok((guest, verdict))
        });
        if matches!(shared, Ok((_, ShareVerdict::Allowed))) {
            return shared;
        }
        // An agent that was lent can allow more than the access to its machine.
        let Some(agent) = self.agent_of_act(act) else {
            return shared;
        };
        let lent = self.lent_to(asker, now).into_iter();
        let mut lent = lent.filter(|lent| lent.agent == agent).map(|lent| {
            let guest = self.human_of(asker);
            let verdict = self.verdict_of(guest, &lent.share, act, now)?;
            Ok((guest, verdict))
        });
        match lent.next() {
            Some(Ok(found)) => Ok(found),
            Some(Err(refusal)) => shared.map_err(|_| refusal),
            None => shared,
        }
    }

    fn verdict_of(
        &self,
        guest: Human,
        share: &Share,
        act: &GuestAct,
        now: u64,
    ) -> Result<ShareVerdict, ShareRefusal> {
        let verdict = share.may_act(act, self.is_looser(act), self.id(), now)?;
        // Below full access nobody writes to an agent, also not by a message of their own
        // that they then allow.
        if let GuestAct::Decide {
            message,
            allow: true,
        } = act
            && share.level != ShareLevel::Full
            && self.human_of(message.author) == guest
        {
            return Err(ShareRefusal::Level(ShareLevel::Full));
        }
        Ok(verdict)
    }

    /// Whether messages would reach the agent with fewer questions than now.
    fn is_looser(&self, act: &GuestAct) -> bool {
        use murmur_core::Policy::{Ask, Auto, Block, Inbox};
        let strictness = |policy| match policy {
            Auto => 0,
            Inbox => 1,
            Ask => 2,
            Block => 3,
        };
        match act {
            GuestAct::Policy { agent, policy } => {
                let own = self.agents.policy_of(agent);
                // What counts without one of its own depends on who writes.
                let present = own.unwrap_or_else(|| {
                    let machine = self.machine_policy().policy;
                    let here = AgentRef {
                        machine: self.id(),
                        agent: agent.clone(),
                    };
                    let room = self.room_state().strictest_for(&here);
                    room.map_or(machine, |room| room.stricter(machine))
                });
                strictness(*policy) < strictness(present)
            }
            _ => false,
        }
    }

    /// Asks the Human for what a guest may not do alone. It waits with all other
    /// changes, and the same question is not asked twice.
    pub fn ask_for_guest(
        &mut self,
        asker: MachineId,
        act: &GuestAct,
        now: u64,
    ) -> Result<(), EngineError> {
        let (who, _) = self
            .guest_verdict(asker, act, now)
            .map_err(|_| EngineError::NoSuchGuest)?;
        let (agent, wish) = match act {
            GuestAct::Start { agent, .. } => (agent, GuestWish::Start),
            GuestAct::Policy { agent, policy } => (agent, GuestWish::Policy(*policy)),
            GuestAct::Remove { agent } => (agent, GuestWish::Remove),
            GuestAct::Decide { .. }
            | GuestAct::Reply { .. }
            | GuestAct::Dialog { .. }
            | GuestAct::Write { .. }
            | GuestAct::Stop { .. }
            | GuestAct::Rename { .. }
            | GuestAct::Run { .. }
            | GuestAct::Set { .. } => return Err(EngineError::Internal),
        };
        let claude = self.session_named(agent).ok_or(EngineError::NotEnabled)?;
        let name = self
            .human_name(who)
            .map_or_else(|| "Another person".into(), Into::into);
        let change = Change::ForGuest {
            agent: AgentRef {
                machine: self.id(),
                agent: agent.clone(),
            },
            who,
            name,
            wish,
            claude,
        };
        // Somebody: the Human did not ask for it themselves.
        self.ask_change(Author::Somebody, change, "", now).map(drop)
    }

    /// After the Human's yes. Refused if the access ended meanwhile. Returns whether the daemon has to start the agent.
    pub fn grant_guest(
        &mut self,
        (agent, claude): (&Label, &str),
        who: Human,
        wish: GuestWish,
        now: u64,
    ) -> Result<bool, EngineError> {
        let held = self.shares.given.get(&(self.human_of(self.id()), who));
        let share = held.and_then(|(_, share)| share.as_ref());
        let is_full = |share: &Share| {
            share.level == ShareLevel::Full && share.may_look(self.id(), now).is_ok()
        };
        if !share.is_some_and(is_full) && !self.is_lent_fully(agent, who, now) {
            return Err(EngineError::NoSuchGuest);
        }
        // The name can have gone to another one since the question.
        if self.session_named(agent).as_deref() != Some(claude) {
            return Err(EngineError::RequestEnded);
        }
        let agent = agent.clone();
        let act = match wish {
            GuestWish::Start => GuestAct::Start {
                agent,
                unasked: true,
            },
            GuestWish::Policy(policy) => GuestAct::Policy { agent, policy },
            GuestWish::Remove => GuestAct::Remove { agent },
        };
        self.do_and_note(who, &act, now)?;
        Ok(wish == GuestWish::Start)
    }
}
