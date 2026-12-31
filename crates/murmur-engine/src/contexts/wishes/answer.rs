//! What becomes of a proposal, and who hears of it.

use murmur_core::quote;
use murmur_proto::{
    AgentRef, Author, CONTEXT_TOLD_MILLIS, ContextAnswer, ContextEnd, ContextEvent, ContextOf,
    ContextPart, ContextRefused, EntryId, Event, MAX_CONTEXT_NOTE, Packed,
};

use super::{super::text::version_id, Asker, Wish};
use crate::{Engine, EngineError};

/// How much of a note the agent hears.
const NOTE_UNITS: usize = 500;

impl Engine {
    fn open_wish(&self, id: EntryId) -> Result<Wish, EngineError> {
        let mut open = self.open_wishes().into_iter();
        if let Some((_, wish)) = open.find(|(open, _)| *open == id) {
            return Ok(wish.clone());
        }
        let all = self.all_wishes();
        let known = all.iter().find(|(known, ..)| *known == id);
        Err(match known.is_some_and(|(.., end)| end.answer.is_some()) {
            true => ContextRefused::Answered,
            false => ContextRefused::NoProposal,
        }
        .into())
    }

    fn end_wish(
        &mut self,
        id: EntryId,
        how: ContextEnd,
        note: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        if note.chars().count() > MAX_CONTEXT_NOTE {
            return Err(ContextRefused::Note.into());
        }
        let answer = ContextAnswer {
            how,
            note: note.trim().to_owned(),
            at: 0,
        };
        // Whether it was read is nobody else's business.
        let to = match (how, self.contexts.wishes.asked.get(&id)) {
            (ContextEnd::Withdrawn, Some(wish)) => match &wish.of {
                ContextOf::Agent(agent) => agent.machine,
                ContextOf::Global | ContextOf::Room => id.author,
            },
            _ => id.author,
        };
        let answer = Packed::new(&answer).map_err(|_| EngineError::Internal)?;
        let event = Event::Context(ContextEvent::Answered {
            wish: id,
            to,
            answer,
        });
        self.record_for_room(event, now)?;
        Ok(())
    }

    /// The Human's yes. `over`: the version that they saw. `text`: they changed the
    /// proposal first. Whether they are the Human is for the caller to check.
    pub fn accept_context(
        &mut self,
        by: Author,
        id: EntryId,
        over: &str,
        text: Option<String>,
        note: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let wish = self.open_wish(id)?;
        let of = self.present(&wish.of);
        self.require_own_text(&of)?;
        let versions = self.text_versions(&of);
        let held = versions
            .first()
            .map_or(("", ""), |one| (&one.text, &one.id));
        if held.1 != over {
            return Err(ContextRefused::Changed.into());
        }
        let result = wish.wish.over(held.0);
        let text = text.unwrap_or_else(|| result.clone());
        let how = match text == result {
            true => ContextEnd::Accepted,
            false => ContextEnd::Changed,
        };
        let from = self.asker_name(id, &wish);
        self.transact(now, |engine| {
            let over = Some(over.to_owned());
            engine.write_text(by, of, text, over, from, now)?;
            engine.end_wish(id, how, note, now)
        })
    }

    /// An agent by its address, a Human by their name.
    fn asker_name(&self, id: EntryId, wish: &Wish) -> Option<String> {
        match self.asker(id, wish) {
            Asker::Agent(agent) => self.address_of(&agent).map(|agent| agent.to_string()),
            Asker::Human(_) if self.is_same_human(id.author) => None,
            Asker::Human(human) => self.human_name(human).map(Into::into),
        }
    }

    pub fn refuse_context(&mut self, id: EntryId, note: &str, now: u64) -> Result<(), EngineError> {
        let wish = self.open_wish(id)?;
        self.require_own_text(&self.present(&wish.of))?;
        self.end_wish(id, ContextEnd::Refused, note, now)
    }

    pub fn withdraw_context(&mut self, id: EntryId, now: u64) -> Result<(), EngineError> {
        self.open_wish(id)?;
        if !self.is_same_human(id.author) {
            return Err(ContextRefused::NoProposal.into());
        }
        self.end_wish(id, ContextEnd::Withdrawn, "", now)
    }

    /// The Human read the answer to their proposal.
    pub fn context_answer_seen(&mut self, id: EntryId, now: u64) -> Result<(), EngineError> {
        let is_known = self.contexts.wishes.asked.contains_key(&id);
        if !is_known || !self.is_same_human(id.author) {
            return Err(ContextRefused::NoProposal.into());
        }
        let is_told = self
            .context_proposals(now)
            .iter()
            .any(|one| one.id == id && one.answer.is_some());
        match is_told {
            true => self.end_wish(id, ContextEnd::Seen, "", now),
            false => Ok(()),
        }
    }

    /// What an agent hears about its latest proposal for each text.
    pub(in crate::contexts) fn answers_for(&self, agent: &AgentRef, now: u64) -> Vec<ContextPart> {
        let asker = Asker::Agent(agent.clone());
        let mut parts: Vec<ContextPart> = Vec::new();
        for (id, wish, outcome) in self.all_wishes() {
            let is_renamed = |one: &Asker| {
                matches!(one, Asker::Agent(old)
                    if self.room_state().new_name(old).as_ref() == Some(agent))
            };
            let by = self.asker(id, wish);
            let (true, Some(answer)) = (by == asker || is_renamed(&by), outcome.answer) else {
                continue;
            };
            let what = match self.present(&wish.of) {
                ContextOf::Global => "all agents".to_owned(),
                ContextOf::Room => "the room".into(),
                ContextOf::Agent(of) if of == *agent => "you".into(),
                ContextOf::Agent(of) => of.agent.to_string(),
            };
            let how = match answer.how {
                ContextEnd::Accepted => "accepted",
                ContextEnd::Changed => "changed and accepted",
                _ => "refused",
            };
            let key = format!("answer {what}");
            parts.retain(|part| part.key != key);
            if answer.at.saturating_add(CONTEXT_TOLD_MILLIS) <= now {
                continue;
            }
            let mut text = format!("The Human {how} your proposal for the text of {what}.\n");
            if !answer.note.is_empty() {
                let note = quote::block(&answer.note, NOTE_UNITS).text;
                text += &format!("Their note:\n{note}\n");
            }
            parts.push(ContextPart {
                key,
                text,
                cut: false,
                mark: format!("{}-{}", version_id(id.author, id.sequence), how),
            });
        }
        // The newest few are enough, and may not push out the texts.
        let surplus = parts.len().saturating_sub(3);
        parts.drain(..surplus);
        parts
    }
}
