//! What the Human does with messages that they wrote: takes them back before the agent
//! has them, and writes them again.

use murmur_core::{Address, Recipient};
use murmur_proto::{
    Delivery, EntryId, Event, Message, NamedSubagent, Reason, Sender, Sent, decode,
};

use crate::{Engine, EngineError, engine::MAX_TEXT, versions::inside};

/// One that can be written again.
struct Written {
    id: EntryId,
    message: Message,
    subagent: Option<NamedSubagent>,
}

impl Engine {
    /// Takes back what no agent has yet, and returns how many that were. Fails if all of
    /// them arrived.
    pub fn take_back(&mut self, messages: &[EntryId], now: u64) -> Result<usize, EngineError> {
        for id in messages {
            self.own_message(*id)?;
        }
        let open: Vec<_> = messages
            .iter()
            .filter(|id| self.messages.is_open(**id))
            .copied()
            .collect();
        if open.is_empty() {
            return Err(EngineError::Arrived);
        }
        self.transact(now, |engine| {
            for id in &open {
                engine.record(Event::TakenBack { message: *id }, now)?;
                // A machine with an older murmur understands this one.
                let own = engine.id();
                if id.author == own && engine.messages.receiver(*id) != Some(own) {
                    engine.progress(*id, Delivery::Expired, now)?;
                }
            }
            Ok(open.len())
        })
    }

    /// Writes messages again that did not arrive, and takes those back that still wait.
    /// What the agents have already is left out.
    pub fn write_again(
        &mut self,
        messages: &[EntryId],
        text: Option<&str>,
        now: u64,
    ) -> Result<Vec<Sent>, EngineError> {
        if let Some(size) = text.map(str::len).filter(|size| *size > MAX_TEXT) {
            return Err(EngineError::TextTooLong(size));
        }
        let mut left = Vec::new();
        for id in messages {
            let mut written = self.own_message(*id)?;
            if self.state(*id) == Some(Delivery::Delivered) {
                continue;
            }
            if let Some(text) = text {
                written.message.text = text.to_owned();
            }
            written.message.to = self.present(&written.message)?;
            left.push(written);
        }
        if left.is_empty() {
            return Err(EngineError::Arrived);
        }
        self.transact(now, |engine| {
            let mut sent = Vec::with_capacity(left.len());
            for Written {
                id,
                message,
                subagent,
            } in left
            {
                if engine.messages.is_open(id) {
                    engine.take_back(&[id], now)?;
                }
                let to = message.to.clone();
                let id = match subagent {
                    Some(subagent) => engine.tell_subagent(&to, &subagent, message.text, now)?,
                    None => engine.write_copy(id, message, now)?,
                };
                sent.push((id, to));
            }
            engine.route_arrivals(now)?;
            let state = |id| engine.state(id).unwrap_or(Delivery::Queued);
            let sent = sent.into_iter().map(|(id, to)| Sent {
                id,
                to,
                state: state(id),
            });
            Ok(sent.collect())
        })
    }

    fn write_copy(
        &mut self,
        old: EntryId,
        message: Message,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        // Agents may work together on it, if they could before.
        if let Some(reason) = self.reason_for(old).filter(|it| *it != Reason::default()) {
            self.explain_next(reason, now)?;
        }
        self.record(Event::Message(message), now)
    }

    /// Who has the name of the receiver now.
    fn present(&self, message: &Message) -> Result<Address, EngineError> {
        let mut to = message.to.clone();
        if let Some(name) = self.members.name(message.machine) {
            to.machine = name;
        }
        match self.require_agent(&to) {
            Ok(()) => Ok(to),
            Err(EngineError::AgentRenamed(_, new)) => {
                self.require_agent(&new)?;
                Ok(new)
            }
            Err(error) => Err(error),
        }
    }

    /// Only what this Human wrote.
    fn own_message(&self, id: EntryId) -> Result<Written, EngineError> {
        let stored = self.store.shown(id.author, id.sequence)?;
        let event = stored.and_then(|shown| decode::<Event>(&shown.entry.body).ok());
        let event = event.map(|event| inside(&event).unwrap_or(event));
        let (message, subagent) = match event {
            Some(Event::Message(message)) => (message, None),
            Some(Event::ToSubagent { message, subagent }) => (message, subagent.read().ok()),
            _ => return Err(EngineError::MessageGone),
        };
        let is_own = message.from == Sender::User && self.is_same_human(id.author);
        if !is_own || self.state(id).is_none() {
            return Err(EngineError::MessageGone);
        }
        Ok(Written {
            id,
            message,
            subagent,
        })
    }
}
