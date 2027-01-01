//! What a Human lets other people do with their agents in this room.
//!
//! The word of each Human counts for their own agents only. Nothing here changes who
//! is who: a guest stays a guest, and all that they do is done by a machine of the
//! Human who gave the access, after `Engine::guest_verdict`.

use std::collections::BTreeMap;

use murmur_core::{Address, Label, MachineId, Recipient, Timestamp};
use murmur_proto::{
    AgentRef, Author, Change, EntryId, Event, GuestAct, GuestAgent, GuestView, GuestWish, HumanId,
    Item, Packed, Scope, Sender, Share, ShareLevel, ShareRefusal, ShareVerdict,
};

use crate::{DialogError, Draft, Engine, EngineError, members::Moment};

/// Entries of a page of the history.
const GUEST_PAGE: usize = 50;

/// `None` is the owner of the room.
type Human = Option<HumanId>;
/// Who gave it, and who got it.
type Between = (Human, Human);

#[derive(Debug, Default)]
pub(crate) struct Shares {
    given: BTreeMap<Between, (Moment, Option<Share>)>,
    /// What guests wrote, and who of them.
    written: BTreeMap<EntryId, Human>,
}

impl Shares {
    pub(crate) fn learn(&mut self, at: Moment, between: Between, share: Option<&Packed<Share>>) {
        if self.given.get(&between).is_none_or(|(held, _)| *held < at) {
            // Nobody gets more than what this version understands.
            let share = share.and_then(|share| share.read().ok());
            self.given.insert(between, (at, share));
        }
    }

    /// A machine can say this only of what it wrote itself.
    pub(crate) fn did(&mut self, said: EntryId, who: Human, entry: Option<EntryId>) {
        if let Some(entry) = entry.filter(|entry| entry.author == said.author) {
            self.written.insert(entry, who);
        }
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.written.remove(&id);
    }
}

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
        let (_, share) = match self.guest_share(asker, now) {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let here = self.id();
        let agents = self.agents().into_iter().map(|agent| GuestAgent {
            name: agent.name,
            title: agent.title,
            status: agent.status,
            activity: agent.activity,
            since: agent.since,
        });
        let written_here = |mut items: Vec<Item>| {
            items.retain(|item| item.id.author == here);
            items
        };
        let mut approvals = self.approvals();
        approvals.retain(|item| matches!(&item.event, Event::Message(one) if one.machine == here));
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
            level: share.level,
            until: share.until,
            now,
            agents: agents.collect(),
            approvals,
            questions: written_here(self.questions()),
            dialogs: written_here(self.dialogs()),
            history: self.history_of(before, GUEST_PAGE, |_| true, is_shown)?,
        }))
    }

    /// Whether a guest may have this done here.
    pub fn guest_verdict(
        &self,
        asker: MachineId,
        act: &GuestAct,
        now: u64,
    ) -> Result<(Human, ShareVerdict), ShareRefusal> {
        let (guest, share) = self.guest_share(asker, now)?;
        let verdict = share.may_act(act, self.is_looser(act), self.id(), now)?;
        Ok((guest, verdict))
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
                let present = own.unwrap_or_else(|| self.machine_policy().policy);
                strictness(*policy) < strictness(present)
            }
            _ => false,
        }
    }

    /// Does for a guest what only changes the room: all but starting and stopping, which
    /// the daemon does. The access is checked in the same step. Everything is for agents
    /// of this machine only.
    pub fn act_for_guest(
        &mut self,
        asker: MachineId,
        act: &GuestAct,
        now: u64,
    ) -> Result<Result<ShareVerdict, ShareRefusal>, EngineError> {
        let (guest, verdict) = match self.guest_verdict(asker, act, now) {
            Ok(allowed) => allowed,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if verdict != ShareVerdict::Allowed {
            return Ok(Ok(verdict));
        }
        self.transact(now, |engine| {
            let entry = engine.do_for_guest(act, now)?;
            engine.note_guest(guest, act, entry, now)
        })?;
        Ok(Ok(verdict))
    }

    fn do_for_guest(&mut self, act: &GuestAct, now: u64) -> Result<Option<EntryId>, EngineError> {
        let here = self.members.name(self.id()).ok_or(EngineError::Internal)?;
        let at = |agent: &Label| Address {
            agent: agent.clone(),
            machine: here.clone(),
        };
        match act {
            GuestAct::Decide { message, allow } => {
                let open = self.messages.open_message(*message);
                if open.is_none_or(|open| open.machine != self.id()) {
                    return Err(EngineError::AlreadyDecided);
                }
                self.decide(*message, *allow, now)?;
            }
            GuestAct::Reply { question, text } => {
                let asked = self.questions().into_iter().find(|one| one.id == *question);
                let from = match asked.map(|one| (one.id.author, one.event)) {
                    Some((author, Event::Question(asked))) if author == self.id() => asked.from,
                    _ => return Err(EngineError::AlreadyDecided),
                };
                let draft = Draft {
                    text: text.clone(),
                    reply_to: Some(*question),
                    ..Draft::default()
                };
                return self.write_to(at(&from), draft, now);
            }
            GuestAct::Dialog { dialog, reply } => {
                if dialog.author != self.id() {
                    return Err(DialogError::Closed.into());
                }
                self.answer_dialog(*dialog, reply.clone(), now)?;
            }
            GuestAct::Write { agent, text } => {
                let draft = Draft {
                    text: text.clone(),
                    ..Draft::default()
                };
                return self.write_to(at(agent), draft, now);
            }
            GuestAct::Rename { agent, name } => {
                self.rename_agent(&at(agent), Some(name.clone()), now)?;
            }
            GuestAct::Policy { agent, policy } => {
                self.set_policy(&Scope::Agent(at(agent)), Some(*policy), now)?;
            }
            GuestAct::Remove { agent } => self.dismiss_agent(&at(agent), now)?,
            // What these do is not in the log. Only that they were done is.
            GuestAct::Start { .. } | GuestAct::Stop { .. } => {}
        }
        Ok(None)
    }

    fn write_to(
        &mut self,
        to: Address,
        draft: Draft,
        now: u64,
    ) -> Result<Option<EntryId>, EngineError> {
        let sent = self.send(Sender::User, &Recipient::Agent(to), draft, now)?;
        Ok(sent.first().map(|sent| sent.id))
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
            | GuestAct::Rename { .. } => return Err(EngineError::Internal),
        };
        if !self.agents.has(agent) {
            return Err(EngineError::NotEnabled);
        }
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
        };
        // Somebody: the Human did not ask for it themselves.
        self.ask_change(Author::Somebody, change, "", now).map(drop)
    }

    /// After the Human's yes. Refused if the access ended meanwhile. Returns whether the daemon has to start the agent.
    pub fn grant_guest(
        &mut self,
        (agent, who): (&Label, Human),
        wish: GuestWish,
        now: u64,
    ) -> Result<bool, EngineError> {
        let held = self.shares.given.get(&(self.human_of(self.id()), who));
        let share = held.and_then(|(_, share)| share.as_ref());
        let is_full = |share: &Share| {
            share.level == ShareLevel::Full && share.may_look(self.id(), now).is_ok()
        };
        if !share.is_some_and(is_full) {
            return Err(EngineError::NoSuchGuest);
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
        self.transact(now, |engine| {
            let entry = engine.do_for_guest(&act, now)?;
            engine.note_guest(who, &act, entry, now)
        })?;
        Ok(wish == GuestWish::Start)
    }

    /// Writes down what a guest had done here, in the same step as what came of it.
    pub fn note_guest(
        &mut self,
        who: Human,
        act: &GuestAct,
        entry: Option<EntryId>,
        now: u64,
    ) -> Result<(), EngineError> {
        let act = Packed::new(act).map_err(|_| EngineError::Internal)?;
        self.record(Event::GuestDid { who, act, entry }, now)?;
        Ok(())
    }
}
