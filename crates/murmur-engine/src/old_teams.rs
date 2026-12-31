//! Teams, which a room had until 0.4. Logs still hold what was said about them. It is
//! read here as those versions read it, and `convert` makes the settings of a room of it.
//! That never lets more pass than before. Nothing here is written any more.

mod team;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, Policy};
use murmur_proto::{
    AgentRef, EntryId, Finisher, Language, MAX_DONE, MAX_PURPOSE, MAX_RULES, OldApprovalOf,
    OldChange, ProjectRef, TeamPatch, WorkRole,
};

use self::team::Team;
use crate::room_state::{By, State, Text};

#[derive(Debug, Clone, Default)]
pub(crate) struct OldTeams {
    teams: BTreeMap<Label, Team>,
    /// Where teams and agents went that had this name.
    moved: BTreeMap<Label, Label>,
    renamed: BTreeMap<AgentRef, Label>,
    language: Language,
}

impl OldTeams {
    /// The present name of a team that had this one.
    pub(crate) fn team_name(&self, name: &Label) -> Label {
        follow(name.clone(), self.moved.len(), |name| {
            let is_there = self.teams.contains_key(name);
            self.moved.get(name).filter(|_| !is_there).cloned()
        })
    }

    /// The name that an agent got after this one.
    pub(crate) fn new_name(&self, agent: &AgentRef) -> Option<AgentRef> {
        let last = follow(agent.clone(), self.renamed.len(), |agent| {
            let next = self.renamed.get(agent)?.clone();
            Some(AgentRef {
                agent: next,
                machine: agent.machine,
            })
        });
        (last != *agent).then_some(last)
    }

    fn member(&self, team: &Team, agent: &AgentRef) -> AgentRef {
        match team.members.contains_key(agent) {
            true => agent.clone(),
            false => self.new_name(agent).unwrap_or_else(|| agent.clone()),
        }
    }

    /// What another Human says about their own agents. It founds no team of the owner
    /// and takes no name from one, whatever time their machine claims.
    pub(crate) fn wish_member(&mut self, team: &Label, agent: &AgentRef, member: bool) {
        let team = self.team_name(team);
        let is_owners = self.teams.get(&team).is_some_and(|team| team.is_owners);
        self.set_member(&team, agent, member);
        if let Some(team) = self.teams.get_mut(&team) {
            team.is_owners = is_owners;
        }
    }

    pub(crate) fn set_member(&mut self, team: &Label, agent: &AgentRef, member: bool) {
        if !member {
            if let Some(known) = self.teams.get_mut(team) {
                known.remove(agent);
            }
            return self.drop_empty(team);
        }
        self.moved.remove(team);
        let team = self.teams.entry(team.clone()).or_default();
        team.is_owners = true;
        let roles = team.members.entry(agent.clone());
        roles.or_insert_with(|| vec![WorkRole::Worker]);
    }

    fn drop_empty(&mut self, team: &Label) {
        if self.teams.get(team).is_some_and(Team::is_over) {
            self.teams.remove(team);
        }
    }

    /// An agent is gone from the room, with all that was said about it.
    pub(crate) fn remove_agent(&mut self, agent: &AgentRef) {
        for team in self.teams.values_mut() {
            team.remove(agent);
        }
        self.teams.retain(|_, team| !team.is_over());
    }

    /// See `State::free_name`.
    pub(crate) fn free_name(&mut self, agent: &AgentRef) {
        self.renamed.remove(agent);
        self.remove_agent(agent);
    }

    pub(crate) fn rename_agent(&mut self, from: &AgentRef, to: &Label) {
        let new = AgentRef {
            machine: from.machine,
            agent: to.clone(),
        };
        for team in self.teams.values_mut() {
            team.rename(from, &new);
        }
        self.renamed.remove(&new);
        self.renamed.insert(from.clone(), to.clone());
    }

    pub(crate) fn patch(&mut self, name: &Label, patch: &TeamPatch, by: &By) {
        // A new team says its own name, so it is not taken for the one that had it.
        let is_new = patch.name.as_ref() == Some(name);
        if is_new {
            self.moved.remove(name);
        }
        let name = self.team_name(name);
        if patch.deleted {
            self.teams.remove(&name);
            return;
        }
        let team = self.teams.entry(name.clone()).or_default();
        team.write(patch, by);
        self.language = team.language;
        for one in &patch.roles {
            if let Some(team) = self.teams.get(&name) {
                let agent = self.member(team, &one.agent);
                let team = self.teams.get_mut(&name);
                if let Some(roles) = team.and_then(|team| team.members.get_mut(&agent)) {
                    roles.clone_from(&one.roles);
                    roles.sort_unstable();
                    roles.dedup();
                }
            }
        }
        if let Some(new) = patch.name.as_ref().filter(|new| **new != name) {
            self.rename_team(&name, new);
        }
    }

    /// Two machines that were apart can choose the same name. The first keeps it.
    fn rename_team(&mut self, from: &Label, to: &Label) {
        let is_owners = |team: &Team| team.is_owners || team.is_made;
        if self.teams.get(to).is_some_and(is_owners) {
            return;
        }
        let Some(mut team) = self.teams.remove(from) else {
            return;
        };
        if let Some(wished) = self.teams.remove(to) {
            for (agent, roles) in wished.members {
                team.members.entry(agent).or_insert(roles);
            }
        }
        self.teams.insert(to.clone(), team);
        self.moved.remove(to);
        self.moved.insert(from.clone(), to.clone());
    }

    /// What follows from a yes. `members`: for whom it counts.
    pub(crate) fn grant(&mut self, id: EntryId, change: &OldChange, members: &[AgentRef]) {
        if let OldChange::Member {
            team,
            agent,
            member: false,
            ..
        } = change
        {
            return self.set_member(&self.team_name(team), &agent.clone(), false);
        }
        let name = self.team_name(team_of(change));
        if let OldChange::Member { agent, .. } = change {
            self.set_member(&name, agent, true);
        }
        let Some(team) = self.teams.get(&name) else {
            return;
        };
        let known: Vec<_> = members.iter().map(|one| self.member(team, one)).collect();
        let about = match change {
            OldChange::Approval {
                of: OldApprovalOf::Member { agent, .. },
                ..
            } => Some(self.member(team, agent)),
            _ => None,
        };
        let Some(team) = self.teams.get_mut(&name) else {
            return;
        };
        let named = known
            .into_iter()
            .filter(|one| team.members.contains_key(one));
        let named: BTreeSet<_> = named.collect();
        team.grant(id, change, about, named);
    }

    /// The settings of a room that come closest, and are never looser.
    pub(crate) fn convert(&self) -> State {
        let teams = || self.teams.values();
        let mut room = State {
            language: self.language,
            tasks: teams().any(|team| team.tasks),
            lead_begins: teams().any(|_| true) && teams().all(|team| team.lead_begins),
            ..State::default()
        };
        if teams().any(|team| team.finisher == Finisher::Human) {
            room.finisher = Finisher::Human;
        }
        room.purpose = self.joined(|team| &team.purpose, MAX_PURPOSE);
        room.done = self.joined(|team| &team.done, MAX_DONE);
        room.rules = self.joined(|team| &team.rules, MAX_RULES);
        // A setting names those for whom it counts, so that of one team can stay as it is.
        let mut set = teams().filter(|team| !team.approval.is_empty());
        let is_split = match (set.next(), set.next()) {
            (Some(only), None) => {
                room.approval.clone_from(&only.approval);
                false
            }
            (_, other) => other.is_some(),
        };
        if is_split {
            let says = teams().filter_map(Team::strictest_for_lead);
            room.kept_for_lead = says.reduce(Policy::stricter);
        }
        let mut projects: BTreeMap<&AgentRef, Vec<ProjectRef>> = BTreeMap::new();
        for team in teams() {
            for (agent, roles) in &team.members {
                let all: &mut Vec<WorkRole> = room.roles.entry(agent.clone()).or_default();
                all.extend(roles);
                all.sort_unstable();
                all.dedup();
                let known = projects.entry(agent).or_default();
                // One that had no tasks gets none through another team.
                let counts = team.tasks || !room.tasks;
                for one in team.projects.iter().filter(|_| counts) {
                    if known.iter().all(|held| held.id != one.id) {
                        known.push(ProjectRef {
                            id: one.id.clone(),
                            key: one.key.clone(),
                            review: one.review.clone(),
                        });
                    }
                }
                if let Some(policy) = team.strictest_for(agent, is_split) {
                    let kept = room.kept.entry(agent.clone()).or_insert(policy);
                    *kept = kept.stricter(policy);
                }
            }
        }
        // Between several, the Human chooses.
        for (agent, mut projects) in projects {
            if let (Some(only), true) = (projects.pop(), projects.is_empty()) {
                room.work.insert(agent.clone(), only);
            }
        }
        room
    }

    /// The texts of all teams, each under the name of its team if there are several.
    fn joined(&self, text: impl Fn(&Team) -> &Text, most: usize) -> Text {
        let teams = self.teams.iter().map(|(name, team)| (name, text(team)));
        let written: Vec<_> = teams.filter(|(_, text)| !text.text.is_empty()).collect();
        let [(_, first), others @ ..] = written.as_slice() else {
            return Text::default();
        };
        if others.is_empty() {
            let mut only = (*first).clone();
            only.text = only.text.chars().take(most).collect();
            return only;
        }
        let parts = written
            .iter()
            .map(|(name, text)| format!("{name}: {}", text.text));
        let all = parts.collect::<Vec<_>>().join("\n\n");
        // It is the word of the last one who wrote, and of the Human only if all are.
        let by = written.iter().filter_map(|(_, text)| text.by.clone());
        let last = by.clone().max_by_key(|(.., at)| *at);
        let other = by
            .into_iter()
            .find(|(by, ..)| *by != murmur_proto::Author::Human);
        Text {
            text: all.chars().take(most).collect(),
            by: other.or(last),
            ..Text::default()
        }
    }
}

/// The team that a change is about.
fn team_of(change: &OldChange) -> &Label {
    match change {
        OldChange::Approval {
            of: OldApprovalOf::Team(team) | OldApprovalOf::Member { team, .. },
            ..
        }
        | OldChange::Member { team, .. }
        | OldChange::Team { team, .. }
        | OldChange::Tasks { team, .. }
        | OldChange::Project { team, .. }
        | OldChange::Finisher { team, .. }
        | OldChange::LeadBegins { team, .. } => team,
    }
}

/// Goes on as long as there is a next one. Names can go round in a circle.
fn follow<T>(mut now: T, most: usize, next: impl Fn(&T) -> Option<T>) -> T {
    for _ in 0..most {
        match next(&now) {
            Some(new) => now = new,
            None => break,
        }
    }
    now
}
