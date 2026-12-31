//! What the Human writes to one subagent of an agent. The subagent's own hooks take
//! it. The agent never gets it, since it would act on words for somebody else.

use murmur_core::{Address, Policy};
use murmur_proto::{
    Delivery, EntryId, Event, Item, MAX_SUBAGENT_TEXT, Message, NamedSubagent, Packed,
    SUBAGENT_LINE, Sender,
};

use crate::{Engine, EngineError};

/// What a text takes up in the output of a hook, about.
fn cost(text: &str) -> usize {
    text.len() + text.lines().count() * SUBAGENT_LINE
}

impl Engine {
    /// Writes to a subagent, as the Human. See `name_subagent` for who that is.
    pub fn tell_subagent(
        &mut self,
        agent: &Address,
        subagent: &NamedSubagent,
        text: String,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let size = cost(&text);
        if size > MAX_SUBAGENT_TEXT {
            return Err(EngineError::SubagentText(size));
        }
        let machine = self.find_agent(agent)?;
        self.require_same_human(machine)?;
        let event = Event::ToSubagent {
            message: Message {
                from: Sender::User,
                to: agent.clone(),
                machine,
                group: None,
                text,
                attachments: Vec::new(),
                reply_to: None,
                hops: 0,
            },
            subagent: Packed::new(subagent).map_err(|_| EngineError::Internal)?,
        };
        self.transact(now, |engine| {
            let id = engine.record(event, now)?;
            engine.route_asides(now)?;
            Ok(id)
        })
    }

    /// Decides about messages that have just reached this machine, and closes those
    /// whose subagent ended.
    pub(crate) fn route_asides(&mut self, now: u64) -> Result<(), EngineError> {
        let own = self.id();
        let mut moved = Vec::new();
        for (id, message, state, subagent) in self.messages.open_asides() {
            if message.machine == own && self.may_route(id.author) {
                let next = self.aside_state(id, message, subagent);
                moved.extend((next != state).then_some((id, next)));
            }
        }
        for (id, state) in moved {
            self.progress(id, state, now)?;
        }
        Ok(())
    }

    fn aside_state(&self, id: EntryId, message: &Message, subagent: &str) -> Delivery {
        let is_right = message.from == Sender::User
            && self.is_same_human(id.author)
            && message.attachments.is_empty()
            && cost(&message.text) <= MAX_SUBAGENT_TEXT;
        let session = self.agents.session_of(&message.to.agent);
        let mut agents = self.agents.iter();
        let agent = session.and_then(|session| agents.find(|(one, _)| **one == session));
        match agent {
            _ if !is_right => Delivery::Rejected,
            Some(_) if self.policy_for(id, message) == Some(Policy::Block) => Delivery::Rejected,
            Some((_, agent)) if agent.runs(subagent) => Delivery::Ready,
            _ => Delivery::Expired,
        }
    }

    /// What waits for a subagent, oldest first, as much as one hook can show. Call
    /// `delivered` once it was handed over.
    pub fn ready_for_subagent(
        &mut self,
        claude_session: &str,
        subagent: &str,
    ) -> Result<Vec<Item>, EngineError> {
        self.agents.session(claude_session)?;
        let waiting = self.messages.open_asides();
        let ids = waiting.filter(|(_, message, state, to)| {
            let session = || self.agents.session_of(&message.to.agent);
            *state == Delivery::Ready
                && to.as_str() == subagent
                && message.machine == self.id()
                && session().as_deref() == Some(claude_session)
        });
        let ids = ids.map(|(id, ..)| id).collect();
        let mut left = MAX_SUBAGENT_TEXT;
        let mut items = self.items(ids)?;
        // The rest comes with its next tool, in the same order.
        let fitting = items.iter().take_while(|item| {
            let Event::ToSubagent { message, .. } = &item.event else {
                return false;
            };
            let rest = left.checked_sub(cost(&message.text));
            left = rest.unwrap_or(0);
            rest.is_some()
        });
        let fitting = fitting.count();
        items.truncate(fitting);
        Ok(items)
    }
}
