//! What leads wrote down for the next one.

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{AgentRef, Event, Held, LeadNotes, MAX_LEAD_NOTES, Packed, Refused, ShownNotes};

use crate::{Engine, EngineError};

impl Engine {
    /// Replaces the notes of an agent here. Only one that leads or led has any: what it
    /// knows must not be lost when it steps down.
    pub fn write_lead_notes(
        &mut self,
        claude_session: &str,
        text: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let (agent, text) = (self.address(claude_session)?.agent, text.trim());
        let own = self.id();
        if !self.has_led(own, &agent) {
            return Err(Refused::Held(Held::NotLeading).into());
        }
        if text.len() > MAX_LEAD_NOTES {
            return Err(Refused::RoomText {
                field: "text of the notes",
                count: text.len(),
                most: MAX_LEAD_NOTES,
            }
            .into());
        }
        let known = self.leads.notes.get(&(own, agent.clone()));
        if known.is_some_and(|(.., before)| before == text) {
            return Ok(());
        }
        let replaced = known.map(|(at, ..)| at.0);
        let notes = LeadNotes {
            agent,
            text: text.to_owned(),
        };
        let notes = Packed::new(&notes).map_err(|_| EngineError::Internal)?;
        self.record_over(replaced, Event::LeadNotes(notes), now)?;
        Ok(())
    }

    fn has_led(&self, machine: MachineId, agent: &Label) -> bool {
        let people = &self.board.people;
        people.choices.all().any(|(at, one)| {
            let named = AgentRef {
                machine: one.machine,
                agent: one.agent.clone(),
            };
            one.machine == machine
                && (one.agent == *agent || people.present(&named, *at).agent == *agent)
        })
    }

    /// What leads wrote down, the present one first and then the latest. Nothing on the
    /// machines of guests.
    pub fn lead_notes(&self) -> Vec<ShownNotes> {
        if !self.is_owners() {
            return Vec::new();
        }
        let lead = self.last_lead();
        let all = self.leads.notes.iter();
        let mut all: Vec<_> = all
            .filter(|((machine, agent), (.., text))| {
                !text.is_empty() && self.has_led(*machine, agent)
            })
            .collect();
        all.sort_by_key(|((machine, agent), (at, ..))| {
            let leads = |lead: &crate::Lead| lead.machine == *machine && lead.agent == *agent;
            let is_present = lead.as_ref().is_some_and(leads);
            (!is_present, std::cmp::Reverse(*at))
        });
        let shown = all
            .into_iter()
            .filter_map(|((machine, agent), (_, at, text))| {
                let by = Address {
                    agent: agent.clone(),
                    machine: self.last_name(*machine)?,
                };
                let text = text.clone();
                Some(ShownNotes { by, at: *at, text })
            });
        shown.collect()
    }
}
