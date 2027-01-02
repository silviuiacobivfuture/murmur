//! Who led when, and what agents are called by now. Entries name agents by the
//! name they had, and one that got another name is still the same.

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId};
use murmur_proto::{AgentRef, EntryId};

use crate::{leads::Choices, members::Moment};

#[derive(Debug, Default)]
pub(crate) struct People {
    pub(crate) choices: Choices,
    renamed: BTreeMap<MachineId, BTreeMap<Moment, (Label, Label)>>,
}

impl People {
    /// By the agent's own machine, which is the author.
    pub(crate) fn renamed(&mut self, at: Moment, from: &Label, to: &Label) {
        let renames = self.renamed.entry(at.1).or_default();
        renames.insert(at, (from.clone(), to.clone()));
    }

    /// The same agent under its present name.
    pub(crate) fn present(&self, agent: &AgentRef, at: Moment) -> AgentRef {
        let mut name = &agent.agent;
        let renames = self.renamed.get(&agent.machine);
        let later = renames.into_iter().flat_map(|all| all.range(at..));
        for (_, (from, to)) in later {
            if from == name {
                name = to;
            }
        }
        AgentRef {
            machine: agent.machine,
            agent: name.clone(),
        }
    }

    pub(super) fn lead_at(&self, at: Moment) -> Option<AgentRef> {
        let (chosen, lead) = self.choices.at(Some(at))?;
        let id = EntryId {
            author: chosen.1,
            sequence: chosen.2,
        };
        if self.choices.has_ended(id, at) {
            return None;
        }
        let lead = AgentRef {
            machine: lead.machine,
            agent: lead.agent.clone(),
        };
        Some(self.present(&lead, chosen))
    }

    /// When the lead was last chosen. What it does must count as later.
    pub(super) fn last_choice(&self) -> Option<Moment> {
        self.choices.last()
    }
}
