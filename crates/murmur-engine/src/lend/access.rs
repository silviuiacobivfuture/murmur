//! What a loan lets its person do. All of it goes the way of `share`: their machine asks
//! the one that has the agent, which looks here each time and then does it itself.

use std::collections::BTreeSet;

use murmur_core::{Label, MachineId};
use murmur_proto::{
    EntryId, Event, GuestAct, HumanId, Item, Loan, Sender, Share, ShareLevel, WishState,
};

use crate::{Engine, EngineError};

/// An agent here that somebody has now.
pub(crate) struct Lent {
    /// As it is called now.
    pub agent: Label,
    /// What came before is none of their business.
    pub since: u64,
    pub share: Share,
}

fn place(wish: EntryId) -> String {
    let author: String = wish.author.0.iter().map(|b| format!("{b:02x}")).collect();
    format!("loan {author} {}", wish.sequence)
}

impl Engine {
    /// Notes which Claude each loan of an agent here is for. Another one that gets its
    /// name later is not lent by that.
    pub(crate) fn pin_loans(&mut self, now: u64) -> Result<(), EngineError> {
        let (here, own) = (self.id(), self.human_of(self.id()));
        let all = self.wishes(now);
        let mut new = Vec::new();
        for wish in all.iter().filter(|wish| wish.to == own) {
            if let Some(loan) = wish.loan.filter(|loan| loan.agent.machine == here)
                && self.setting(&place(wish.id))?.is_none()
            {
                // Without one of that name, nobody is lent for good.
                let claude = self.session_named(&loan.agent.agent).unwrap_or_default();
                new.push((wish.id, claude));
            }
        }
        for (wish, claude) in new {
            self.set_setting(&place(wish), claude.as_bytes())?;
        }
        Ok(())
    }

    /// The agent of a loan, if it is here and still the one that was lent.
    fn lent_agent(&self, wish: EntryId) -> Option<Label> {
        let claude = self.setting(&place(wish)).ok().flatten()?;
        let mut agents = self.agents.iter();
        let found = agents.find(|(session, _)| session.as_bytes() == claude);
        found.map(|(_, agent)| agent.name.clone())
    }

    /// Agents here that a person has now. `asker` is the key of the connection.
    pub(crate) fn lent_to(&self, asker: MachineId, now: u64) -> Vec<Lent> {
        let (here, own) = (self.id(), self.human_of(self.id()));
        let guest = match self.members.human(asker) {
            Some(guest) if guest != own && self.members.contains(asker) => guest,
            _ => return Vec::new(),
        };
        if self.is_person_blocked(guest) {
            return Vec::new();
        }
        let all = self.wishes(now).into_iter();
        let counts = all
            .filter(|wish| wish.from == guest && wish.to == own && wish.state == WishState::Lent);
        let lent = counts.filter_map(|wish| {
            let loan = wish.loan.filter(|loan| loan.agent.machine == here)?;
            Some(Lent {
                agent: self.lent_agent(wish.id)?,
                since: wish.lent_at,
                share: Share {
                    level: loan.level,
                    machines: BTreeSet::from([here]),
                    until: loan.until,
                    trusted: loan.trusted.clone(),
                },
            })
        });
        lent.collect()
    }

    /// Whom something that a guest wants is about.
    pub(crate) fn agent_of_act(&self, act: &GuestAct) -> Option<Label> {
        let of = |items: Vec<Item>, id: &EntryId| {
            let item = items.into_iter().find(|item| item.id == *id)?;
            self.agent_of_item(&item)
        };
        match act {
            GuestAct::Write { agent, .. }
            | GuestAct::Start { agent, .. }
            | GuestAct::Stop { agent }
            | GuestAct::Rename { agent, .. }
            | GuestAct::Policy { agent, .. }
            | GuestAct::Remove { agent }
            | GuestAct::Run { agent, .. }
            | GuestAct::Set { agent, .. } => self.agents.present_name(agent),
            GuestAct::Decide { message, .. } => {
                let open = self.messages.open_message(*message)?;
                let is_here = open.machine == self.id();
                is_here.then(|| open.to.agent.clone())
            }
            GuestAct::Reply { question, .. } => of(self.questions(), question),
            GuestAct::Dialog { dialog, .. } => of(self.dialogs(), dialog),
        }
    }

    fn agent_of_item(&self, item: &Item) -> Option<Label> {
        let agent = match &item.event {
            Event::Question(question) => &question.from,
            Event::Dialog(dialog) => &dialog.from,
            _ => return None,
        };
        (item.id.author == self.id()).then(|| agent.clone())
    }

    /// Whether an item is part of the work with one of these agents, since it was lent.
    pub(crate) fn is_of_lent(&self, item: &Item, lent: &[Lent]) -> bool {
        let here = self.id();
        let is_it = |name: &Label| {
            let name = self.agents.present_name(name);
            let mut lent = lent.iter();
            lent.any(|one| Some(&one.agent) == name.as_ref() && item.timestamp.millis >= one.since)
        };
        let is_by_it = item.id.author == here;
        match &item.event {
            Event::Message(message) => {
                let is_to_it = message.machine == here && is_it(&message.to.agent);
                is_to_it
                    || is_by_it && matches!(&message.from, Sender::Agent(agent) if is_it(agent))
            }
            Event::Answer(answer) => is_by_it && is_it(&answer.from),
            Event::Question(question) => is_by_it && is_it(&question.from),
            Event::Dialog(dialog) => is_by_it && is_it(&dialog.from),
            _ => false,
        }
    }

    /// Loans that this Human got and has now, and from whom.
    pub fn loans_got(&self, now: u64) -> Vec<(Option<HumanId>, Loan)> {
        let own = self.human_of(self.id());
        let all = self.wishes(now).into_iter();
        let got = all.filter(|wish| wish.from == own && wish.state == WishState::Lent);
        got.filter_map(|wish| Some((wish.to, wish.loan.cloned()?)))
            .collect()
    }

    /// Whether the agent is lent to this person with all that a yes of its owner needs.
    pub(crate) fn is_lent_fully(&self, agent: &Label, who: Option<HumanId>, now: u64) -> bool {
        let Some((id, _)) = self
            .machines()
            .into_iter()
            .find(|(id, _)| self.human_of(*id) == who)
        else {
            return false;
        };
        let mut lent = self.lent_to(id, now).into_iter();
        lent.any(|one| one.agent == *agent && one.share.level == ShareLevel::Full)
    }
}
