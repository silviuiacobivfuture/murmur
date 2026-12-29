//! One team: what was written about it, who is in it, and what they may do.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{MachineId, Policy};
use murmur_proto::{
    AgentRef, Author, Change, EntryId, Finisher, Language, PlaneId, TeamPatch, TeamRole,
};

/// Who wrote a text, on which machine, and when.
pub(crate) type By = (Author, MachineId, u64);

#[derive(Debug, Clone, Default)]
pub(crate) struct Text {
    pub(crate) text: String,
    pub(crate) by: Option<By>,
    pub(crate) before: Option<String>,
}

impl Text {
    fn write(&mut self, new: Option<&String>, by: &By) {
        if let Some(new) = new.filter(|new| **new != self.text) {
            let old = std::mem::replace(&mut self.text, new.clone());
            self.before = self.by.is_some().then_some(old);
            self.by = Some(by.clone());
        }
    }
}

/// One yes to an approval setting. `id` is the request.
#[derive(Debug, Clone)]
pub(crate) struct Setting {
    pub(super) id: EntryId,
    pub(crate) policy: Option<Policy>,
    pub(crate) named: BTreeSet<AgentRef>,
}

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
    pub(crate) members: BTreeMap<AgentRef, Vec<TeamRole>>,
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

/// The policy that the last setting is about.
pub(crate) fn present(settings: &[Setting]) -> Option<Policy> {
    settings.last()?.policy
}

/// What counts between two agents, see the top of this file. The lead is in every
/// team, so it counts as named.
fn between(settings: &[Setting], names: impl Fn(&Setting) -> bool) -> Option<Policy> {
    let mut later: Option<Policy> = None;
    for setting in settings.iter().rev() {
        if names(setting) {
            let policy = setting.policy?;
            return Some(later.map_or(policy, |later| later.stricter(policy)));
        }
        later = match (later, setting.policy) {
            (Some(one), Some(other)) => Some(one.stricter(other)),
            (one, other) => one.or(other),
        };
    }
    None
}

impl Team {
    fn settings(&self) -> impl Iterator<Item = &Vec<Setting>> {
        std::iter::once(&self.approval).chain(self.own.values())
    }

    /// Those that the Human has to see before somebody can join them.
    pub(crate) fn in_force(&self) -> impl Iterator<Item = &Setting> {
        let last = self.settings().filter_map(|settings| settings.last());
        last.filter(|setting| setting.policy.is_some())
    }

    pub(crate) fn setting_ids(&self) -> Vec<EntryId> {
        self.in_force().map(|setting| setting.id).collect()
    }

    /// Whether every approval setting of the team counts for a member.
    pub(crate) fn counts(&self, agent: &AgentRef) -> bool {
        self.in_force().all(|setting| setting.named.contains(agent))
    }

    /// Whether its end would change more than texts.
    pub(crate) fn is_guarded(&self) -> bool {
        self.tasks || !self.projects.is_empty() || self.in_force().next().is_some()
    }

    pub(super) fn write(&mut self, patch: &TeamPatch, by: &By) {
        self.is_made = true;
        self.purpose.write(patch.purpose.as_ref(), by);
        self.done.write(patch.done.as_ref(), by);
        self.rules.write(patch.rules.as_ref(), by);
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
        change: &Change,
        about: Option<AgentRef>,
        named: BTreeSet<AgentRef>,
    ) {
        self.is_made |= !matches!(change, Change::Member { .. });
        match change {
            Change::Approval { policy, .. } => {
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
            Change::Member { settings, .. } => {
                let own = self.own.values_mut().flatten();
                let seen = self.approval.iter_mut().chain(own);
                for setting in seen.filter(|setting| settings.contains(&setting.id)) {
                    setting.named.extend(named.iter().cloned());
                }
            }
            Change::Tasks { on, .. } => self.tasks = *on,
            Change::Project {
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
            Change::Finisher { finisher, .. } => self.finisher = *finisher,
            Change::LeadBegins { allowed, .. } => self.lead_begins = *allowed,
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

    /// What this team says about a message, if both are in it.
    pub(super) fn says(
        &self,
        from: &AgentRef,
        to: &AgentRef,
        lead: Option<&AgentRef>,
    ) -> [Option<Policy>; 2] {
        let is_named =
            |setting: &Setting, agent| lead == Some(agent) || setting.named.contains(agent);
        let names = |setting: &Setting| is_named(setting, from) && is_named(setting, to);
        let member = self.own.get(to).and_then(|own| between(own, names));
        [member, between(&self.approval, names)]
    }

    /// The strictest that counts for messages to this member.
    pub(super) fn strictest_for(&self, agent: &AgentRef) -> Option<Policy> {
        let of = |settings: &[Setting]| between(settings, |one| one.named.contains(agent));
        let own = self.own.get(agent).and_then(|own| of(own));
        match (own, of(&self.approval)) {
            (Some(one), Some(other)) => Some(one.stricter(other)),
            (one, other) => one.or(other),
        }
    }
}
