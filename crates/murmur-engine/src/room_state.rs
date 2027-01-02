//! How a room works at one moment, and how each entry changes it. It knows nothing
//! about who may do what: `derive` leaves out what does not count.
//!
//! An approval setting counts only for a pair of agents that the Human saw when they
//! said yes to it. So each setting names its agents, and older ones are kept: if two
//! machines were apart, a pair goes on with the last setting that named both, or with a
//! stricter one that came later.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Policy, Verdict, resolve};
use murmur_proto::{
    AccountId, AgentRef, ApprovalOf, Change, EntryId, Finisher, FlowRules, Language, Level,
    PaceRule, PlaneId, PlanePerson, ProjectRef, RoomPatch, WorkPhase, WorkRole,
};

mod setting;

pub(crate) use self::setting::{Setting, between};
pub(crate) use crate::contexts::text::{By, Stamp, Text};

/// See `murmur_proto::ProjectPace`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pace {
    pub(crate) rule: PaceRule,
    pub(crate) phase: WorkPhase,
    /// murmur began the phase.
    pub(crate) by_murmur: bool,
    /// When it began, in Unix milliseconds.
    pub(crate) since: u64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    pub(crate) purpose: Text,
    pub(crate) done: Text,
    pub(crate) rules: Text,
    pub(crate) language: Language,
    /// Of those for whom somebody said it. See `roles_of`.
    pub(crate) roles: BTreeMap<AgentRef, Vec<WorkRole>>,
    pub(crate) work: BTreeMap<AgentRef, ProjectRef>,
    /// Between all agents, the latest last.
    pub(crate) approval: Vec<Setting>,
    /// What a team said about an agent until 0.4, if that lets less pass than what
    /// counts now. It ends when the Human sets something for the agent or the room.
    pub(crate) kept: BTreeMap<AgentRef, Policy>,
    /// The same for whoever leads, who was in every team. Its own setting came first.
    pub(crate) kept_for_lead: Option<Policy>,
    pub(crate) tasks: bool,
    pub(crate) finisher: Finisher,
    pub(crate) lead_begins: bool,
    /// Those that somebody set. All others are Light.
    pub(crate) levels: BTreeMap<PlaneId, Level>,
    /// What agents run before they finish a task, by project.
    pub(crate) programs: BTreeMap<PlaneId, String>,
    /// When agents write and when they test, by project.
    pub(crate) paces: BTreeMap<PlaneId, Pace>,
    /// Every project that ever came into the room.
    pub(crate) known: BTreeSet<PlaneId>,
    pub(crate) renamed: BTreeMap<AgentRef, Label>,
    pub(crate) plane: Option<(String, String)>,
    /// Which account of the Human there. `None` for what was typed until 0.8.
    pub(crate) account: Option<AccountId>,
    /// The Plane that the projects here are of, also while the room has none.
    pub(crate) plane_of_projects: Option<(String, String)>,
    /// Those that the Human chose for the room, whoever works in them.
    pub(crate) projects: Vec<ProjectRef>,
    pub(crate) you: Option<PlanePerson>,
    /// What the Human of an agent wrote for it alone. It stays with the name while the
    /// agent is away or turned off.
    pub(crate) texts: BTreeMap<AgentRef, Text>,
    /// What other Humans may read of those.
    pub(crate) shown: BTreeMap<AgentRef, String>,
}

impl State {
    /// Takes over what teams said until 0.4. All else stays.
    pub(crate) fn take_over(&mut self, teams: Self) {
        let mut known = std::mem::take(&mut self.known);
        known.extend(teams.work.values().map(|project| project.id.clone()));
        *self = Self {
            known,
            levels: std::mem::take(&mut self.levels),
            programs: std::mem::take(&mut self.programs),
            paces: std::mem::take(&mut self.paces),
            renamed: std::mem::take(&mut self.renamed),
            plane: self.plane.take(),
            account: self.account.take(),
            plane_of_projects: self.plane_of_projects.take(),
            projects: std::mem::take(&mut self.projects),
            you: self.you.take(),
            texts: std::mem::take(&mut self.texts),
            shown: std::mem::take(&mut self.shown),
            ..teams
        };
    }

    /// Whether no agent ever had this project here.
    pub(crate) fn is_new_project(&self, project: &PlaneId) -> bool {
        !self.known.contains(project)
    }

    pub(crate) fn level_of(&self, project: &PlaneId) -> Level {
        self.levels.get(project).cloned().unwrap_or_default()
    }

    /// What murmur makes sure of in a project.
    pub(crate) fn rules_for(&self, project: &PlaneId) -> FlowRules {
        FlowRules::new(&self.level_of(project), self.finisher, self.lead_begins)
    }

    pub(crate) fn pace_of(&self, project: &PlaneId) -> Pace {
        self.paces.get(project).cloned().unwrap_or_default()
    }

    /// Notes when a phase began, which the change itself does not say.
    pub(crate) fn phase_began(&mut self, change: &Change, at: u64) {
        let Change::Pace {
            project,
            phase: Some(_),
            ..
        } = change
        else {
            return;
        };
        if let Some(pace) = self.paces.get_mut(project) {
            pace.since = at;
        }
    }

    /// The policy that the last setting is about.
    pub(crate) fn present(&self) -> Option<Policy> {
        self.approval.last()?.policy
    }

    /// The setting that the Human has to see before it counts for somebody new.
    pub(crate) fn in_force(&self) -> Option<&Setting> {
        self.approval.last().filter(|last| last.policy.is_some())
    }

    pub(crate) fn counts(&self, agent: &AgentRef) -> bool {
        self.in_force()
            .is_none_or(|last| last.named.contains(agent))
    }

    /// Whoever does not lead works, until somebody says otherwise.
    pub(crate) fn roles_of(&self, agent: &AgentRef, leads: bool) -> Vec<WorkRole> {
        let said = self.roles.get(agent).cloned();
        said.unwrap_or_else(|| match leads {
            true => Vec::new(),
            false => vec![WorkRole::Worker],
        })
    }

    /// The agents of a machine about which something was said and that did not go.
    pub(crate) fn agents_on(&self, machine: MachineId) -> Vec<AgentRef> {
        let named = self.approval.iter().flat_map(|setting| &setting.named);
        let said = self.roles.keys().chain(self.work.keys()).chain(named);
        let there: BTreeSet<_> = said.filter(|one| one.machine == machine).collect();
        there.into_iter().cloned().collect()
    }

    /// Whether something was said about an agent of this name that is still there.
    pub(crate) fn knows(&self, agent: &AgentRef) -> bool {
        self.roles.contains_key(agent)
            || self.work.contains_key(agent)
            || self.kept.contains_key(agent)
            || self.approval.iter().any(|one| one.named.contains(agent))
    }

    /// The name that an agent got after this one. Names can go round in a circle, and
    /// somebody else can have the old one by now.
    pub(crate) fn new_name(&self, agent: &AgentRef) -> Option<AgentRef> {
        let mut now = agent.clone();
        for _ in 0..self.renamed.len() {
            match self.renamed.get(&now).filter(|_| !self.knows(&now)) {
                Some(next) => now.agent = next.clone(),
                None => break,
            }
        }
        (now != *agent).then_some(now)
    }

    /// All names that led to this one.
    pub(crate) fn former_names(&self, agent: &AgentRef) -> Vec<Label> {
        let of_machine = self.renamed.keys();
        let of_machine = of_machine.filter(|old| old.machine == agent.machine);
        let led_here = of_machine.filter(|old| self.new_name(old).as_ref() == Some(agent));
        led_here.map(|old| old.agent.clone()).collect()
    }

    /// `id` names the versions that this makes.
    pub(crate) fn patch(&mut self, patch: &RoomPatch, by: &By, id: &str) {
        let stamp = |over: &Option<String>, from: &Option<String>| Stamp {
            id: id.to_owned(),
            over: over.clone(),
            from: from.clone(),
        };
        self.purpose
            .write(patch.purpose.as_ref(), by, stamp(&None, &None));
        self.done
            .write(patch.done.as_ref(), by, stamp(&None, &None));
        self.rules
            .write(patch.rules.as_ref(), by, stamp(&patch.over, &patch.from));
        if let Some(language) = patch.language {
            self.language = language;
        }
        for one in &patch.roles {
            let mut roles = one.roles.clone();
            roles.sort_unstable();
            roles.dedup();
            let agent = self.new_name(&one.agent);
            self.roles
                .insert(agent.unwrap_or_else(|| one.agent.clone()), roles);
        }
    }

    /// Its own machine says that whoever has this name now is not the one who had it.
    pub(crate) fn free_name(&mut self, agent: &AgentRef) {
        self.renamed.remove(agent);
        self.remove_agent(agent);
    }

    /// An agent is gone from the room, with all that was said about it.
    pub(crate) fn remove_agent(&mut self, agent: &AgentRef) {
        self.roles.remove(agent);
        self.work.remove(agent);
        self.kept.remove(agent);
        for setting in &mut self.approval {
            setting.named.remove(agent);
        }
    }

    pub(crate) fn rename_agent(&mut self, from: &AgentRef, to: &Label) {
        let new = AgentRef {
            machine: from.machine,
            agent: to.clone(),
        };
        // The name now belongs to the one that was renamed.
        self.remove_agent(&new);
        self.texts.remove(&new);
        self.shown.remove(&new);
        if let Some(text) = self.texts.remove(from) {
            self.texts.insert(new.clone(), text);
        }
        if let Some(text) = self.shown.remove(from) {
            self.shown.insert(new.clone(), text);
        }
        if let Some(roles) = self.roles.remove(from) {
            self.roles.insert(new.clone(), roles);
        }
        if let Some(project) = self.work.remove(from) {
            self.work.insert(new.clone(), project);
        }
        if let Some(policy) = self.kept.remove(from) {
            self.kept.insert(new.clone(), policy);
        }
        for setting in &mut self.approval {
            if setting.named.remove(from) {
                setting.named.insert(new.clone());
            }
        }
        self.renamed.remove(&new);
        self.renamed.insert(from.clone(), to.clone());
    }

    /// What follows from a yes. `named`: for whom it counts.
    pub(crate) fn grant(&mut self, id: EntryId, change: &Change, named: &[AgentRef]) {
        let present = |agent: &AgentRef| self.new_name(agent).unwrap_or_else(|| agent.clone());
        let named: BTreeSet<_> = named.iter().map(present).collect();
        match change {
            Change::Approval { of, policy } => match of {
                ApprovalOf::Room => {
                    self.kept.retain(|agent, _| !named.contains(agent));
                    self.kept_for_lead = None;
                    self.approval.push(Setting {
                        id,
                        policy: *policy,
                        named,
                    });
                }
                ApprovalOf::Agent(agent) => _ = self.kept.remove(&present(agent)),
                ApprovalOf::Machine(_) => {}
            },
            // For the settings that the Human saw then, and no other.
            Change::Include { settings, .. } => {
                let seen = self.approval.iter_mut();
                for setting in seen.filter(|setting| settings.contains(&setting.id)) {
                    setting.named.extend(named.iter().cloned());
                }
            }
            Change::Work { agent, project } => {
                let agent = present(agent);
                match project {
                    Some(project) => {
                        self.known.insert(project.id.clone());
                        self.work.insert(agent, project.clone());
                    }
                    None => _ = self.work.remove(&agent),
                }
            }
            Change::Level {
                project,
                level,
                first,
                ..
            } => {
                if !first || !self.levels.contains_key(project) {
                    self.levels.insert(project.clone(), level.clone().tidy());
                }
            }
            Change::Program {
                project, command, ..
            } => match command {
                Some(command) => _ = self.programs.insert(project.clone(), command.clone()),
                None => _ = self.programs.remove(project),
            },
            Change::Pace {
                project,
                phase,
                rule,
                murmur,
                ..
            } => {
                let pace = self.paces.entry(project.clone()).or_default();
                pace.rule = rule.unwrap_or(pace.rule);
                if let Some(phase) = phase {
                    (pace.phase, pace.by_murmur) = (*phase, *murmur);
                }
            }
            Change::RoomTasks { on } => self.tasks = *on,
            Change::RoomFinisher { finisher } => self.finisher = *finisher,
            Change::RoomLeadBegins { allowed } => self.lead_begins = *allowed,
            Change::Plane {
                address,
                workspace,
                account,
            } => self.take_plane((address, workspace), account.as_ref()),
            Change::Projects { projects } => self.projects.clone_from(projects),
            Change::You { person } => self.you.clone_from(person),
            _ => {}
        }
    }

    fn take_plane(
        &mut self,
        (address, workspace): (&String, &String),
        account: Option<&AccountId>,
    ) {
        let plane = Some((address.clone(), workspace.clone())).filter(|(to, _)| !to.is_empty());
        if self.plane != plane {
            // Somebody from the old one is nobody there.
            self.you = None;
        }
        // Another Plane does not have these projects. Until 0.8 they stayed, and what
        // old entries mean must not change.
        let is_other = plane.is_some() && self.plane_of_projects.is_some();
        if account.is_some() && is_other && self.plane_of_projects != plane {
            self.work.clear();
            self.projects.clear();
        }
        if plane.is_some() {
            self.plane_of_projects.clone_from(&plane);
        }
        self.account = account.filter(|_| plane.is_some()).cloned();
        self.plane = plane;
    }

    /// The one rule for approvals. `shares`: both agents are of the same Human. The
    /// lead is in every room that has one, so it counts as named.
    pub(crate) fn verdict(
        &self,
        (from, to): (&AgentRef, &AgentRef),
        shares: bool,
        lead: Option<&AgentRef>,
        (agent, machine): (Option<Policy>, Option<Policy>),
    ) -> Verdict {
        let is_named =
            |setting: &Setting, agent| lead == Some(agent) || setting.named.contains(agent);
        let names = |setting: &Setting| is_named(setting, from) && is_named(setting, to);
        let room = shares.then(|| between(&self.approval, names)).flatten();
        let kept = self.kept.get(to).copied();
        let of_lead = self
            .kept_for_lead
            .filter(|_| lead == Some(to) && agent.is_none());
        let kept = kept.into_iter().chain(of_lead).reduce(Policy::stricter);
        resolve(agent, room, machine, kept)
    }

    /// The strictest thing that the room says about messages to an agent.
    pub(crate) fn strictest_for(&self, agent: &AgentRef) -> Option<Policy> {
        let room = between(&self.approval, |one| one.named.contains(agent));
        match (room, self.kept.get(agent).copied()) {
            (Some(one), Some(other)) => Some(one.stricter(other)),
            (one, other) => one.or(other),
        }
    }
}
