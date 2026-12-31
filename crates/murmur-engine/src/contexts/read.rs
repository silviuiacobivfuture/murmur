//! What an agent gets of the texts.

use murmur_core::{Address, Label};
use murmur_proto::{ContextOf, ContextRead, ContextTexts, Written};

use crate::{Engine, EngineError};

impl Engine {
    /// What an agent of this Human gets, in at most `max` units.
    pub fn context_read(
        &self,
        agent: &Address,
        room: Label,
        max: usize,
        now: u64,
    ) -> Result<ContextRead, EngineError> {
        let of = self.meant_text(ContextOf::Agent(agent.clone()))?;
        self.require_own_text(&of)?;
        let ContextOf::Agent(own) = of else {
            return Err(EngineError::Internal);
        };
        let text = self.room_state().texts.get(&own);
        let text = text.map_or_else(Written::default, |text| self.as_written(text));
        let texts = self.wide_texts(room, (agent.to_string(), text));
        let answers = self.answers_for(&own, now);
        let taken = answers
            .iter()
            .map(|part| murmur_core::quote::units(&part.text));
        let mut parts = texts.parts(max.saturating_sub(taken.sum()));
        parts.extend(answers);
        Ok(ContextRead {
            intro: texts.intro(),
            parts,
            subagents: self.subagents_read(),
            notes: Vec::new(),
        })
    }

    /// As `context_read`, for an agent that has no name yet.
    pub fn context_for_all(&self, room: Label, max: usize) -> ContextRead {
        let texts = self.wide_texts(room, Default::default());
        ContextRead {
            intro: texts.intro(),
            parts: texts.parts(max),
            subagents: self.subagents_read(),
            notes: Vec::new(),
        }
    }

    fn wide_texts(&self, room: Label, agent: (String, Written)) -> ContextTexts {
        let settings = self.room_settings();
        let global = self.contexts.now().map(|(_, held)| held);
        let global = global.map_or_else(Written::default, |held| Written {
            text: held.text.clone(),
            by: Some(held.by.clone()),
            machine: Some(held.machine.clone()),
            at: held.at,
            before: None,
        });
        ContextTexts {
            room: Some(room),
            is_foreign: !self.is_owners(),
            purpose: settings.purpose,
            done: settings.done,
            rules: settings.rules,
            global,
            agent,
        }
    }
}
