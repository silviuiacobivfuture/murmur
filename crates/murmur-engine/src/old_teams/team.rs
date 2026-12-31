//! One team, as versions until 0.4 had them. See `old_teams`.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::Policy;
use murmur_proto::{
    AgentRef, EntryId, Finisher, Language, OldChange, PlaneId, TeamPatch, WorkRole,
};

use crate::room_state::{By, Setting, Stamp, Text, between};

#[derive(Debug, Clone)]
pub(crate) struct Project {
    pub(crate) id: PlaneId,
    pub(crate) key: String,
    pub(crate) review: Option<PlaneId>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Team {
    pub(crate) purpose: Text,
    pub(crate) done: Text,
    pub(crate) rules: Text,
    pub(crate) language: Language,
    pub(crate) members: BTreeMap<AgentRef, Vec<WorkRole>>,
    /// Between all members, the latest last.
    pub(crate) approval: Vec<Setting>,
    /// For what one member gets.
    pub(crate) own: BTreeMap<AgentRef, Vec<Setting>>,
    pub(crate) tasks: bool,
    pub(crate) projects: Vec<Project>,
    pub(crate) finisher: Finisher,
    pub(crate) lead_begins: bool,
    /// Somebody set something, so it stays until it is deleted.
    pub(crate) is_made: bool,
    /// The owner put somebody in, so it is more than a wish of another Human.
    pub(crate) is_owners: bool,
}

impl Team {
    pub(super) fn write(&mut self, patch: &TeamPatch, by: &By) {
        self.is_made = true;
        let texts = [
            (&mut self.purpose, &patch.purpose),
            (&mut self.done, &patch.done),
            (&mut self.rules, &patch.rules),
        ];
        for (held, new) in texts {
            let stamp = Stamp {
                id: format!("old-{}", by.2),
                ..Stamp::default()
            };
            held.write(new.as_ref(), by, stamp);
        }
        if let Some(language) = patch.language {
            self.language = language;
        }
    }

    /// Whether nothing is left of it.
    pub(super) fn is_over(&self) -> bool {
        self.members.is_empty() && !self.is_made
    }

    /// Carries out a yes. `about`: the member whose setting it is. `named`: the
    /// members for whom it counts.
    pub(super) fn grant(
        &mut self,
        id: EntryId,
        change: &OldChange,
        about: Option<AgentRef>,
        named: BTreeSet<AgentRef>,
    ) {
        self.is_made |= !matches!(change, OldChange::Member { .. });
        match change {
            OldChange::Approval { policy, .. } => {
                let setting = Setting {
                    id,
                    policy: *policy,
                    named,
                };
                match about {
                    None => self.approval.push(setting),
                    Some(agent) if self.members.contains_key(&agent) => {
                        self.own.entry(agent).or_default().push(setting);
                    }
                    Some(_) => {}
                }
            }
            // For the settings that the Human saw then, and no other.
            OldChange::Member { settings, .. } => {
                let own = self.own.values_mut().flatten();
                let seen = self.approval.iter_mut().chain(own);
                for setting in seen.filter(|setting| settings.contains(&setting.id)) {
                    setting.named.extend(named.iter().cloned());
                }
            }
            OldChange::Tasks { on, .. } => self.tasks = *on,
            OldChange::Project {
                project,
                key,
                on,
                review,
                ..
            } => {
                self.projects.retain(|known| known.id != *project);
                if *on {
                    self.projects.push(Project {
                        id: project.clone(),
                        key: key.clone(),
                        review: review.clone(),
                    });
                }
            }
            OldChange::Finisher { finisher, .. } => self.finisher = *finisher,
            OldChange::LeadBegins { allowed, .. } => self.lead_begins = *allowed,
            _ => {}
        }
    }

    pub(super) fn remove(&mut self, agent: &AgentRef) {
        self.members.remove(agent);
        self.own.remove(agent);
        let own = self.own.values_mut().flatten();
        for setting in self.approval.iter_mut().chain(own) {
            setting.named.remove(agent);
        }
    }

    pub(super) fn rename(&mut self, from: &AgentRef, to: &AgentRef) {
        let Some(roles) = self.members.remove(from) else {
            return;
        };
        // The name now belongs to the one that was renamed.
        self.remove(to);
        self.members.insert(to.clone(), roles);
        if let Some(own) = self.own.remove(from) {
            self.own.insert(to.clone(), own);
        }
        let own = self.own.values_mut().flatten();
        for setting in self.approval.iter_mut().chain(own) {
            if setting.named.remove(from) {
                setting.named.insert(to.clone());
            }
        }
    }

    /// The strictest that counted for messages to this member, from any other one or
    /// from the lead, who was in every team. `all`: also what was set for all members.
    pub(super) fn strictest_for(&self, to: &AgentRef, all: bool) -> Option<Policy> {
        let others = self.members.keys().filter(|from| *from != to).map(Some);
        let says = others.chain([None]).flat_map(|from| {
            let names = |one: &Setting| {
                one.named.contains(to) && from.is_none_or(|from| one.named.contains(from))
            };
            let own = self.own.get(to).and_then(|own| between(own, names));
            let between = between(&self.approval, names).filter(|_| all);
            [own, between]
        });
        says.flatten().reduce(Policy::stricter)
    }

    /// The same for the lead.
    pub(super) fn strictest_for_lead(&self) -> Option<Policy> {
        let of = |from| between(&self.approval, |one| one.named.contains(from));
        self.members.keys().filter_map(of).reduce(Policy::stricter)
    }
}
