//! Labels stand for assignees. A task that is given has exactly one of murmur's,
//! with the name of its agent, and only murmur sets it.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::Label;
use murmur_plane::{Id, Lists, WorkItem};
use murmur_proto::AgentRef;

const BEGIN: &str = "murmur/";
/// For projects in which no state stands for Review. It has a space, so it can
/// never be the label of an agent.
pub(super) const REVIEW: &str = "murmur review";
/// For a result that takes several tasks. Not an agent's either.
pub(super) const GOAL: &str = "murmur goal";
pub(super) const COLOR: &str = "#3f76ff";

/// The label of each agent. Machines are never named in Plane, so two agents with
/// one name get a number. All machines come to the same labels, as they know the
/// same agents.
pub(super) fn names<'a>(
    agents: impl IntoIterator<Item = &'a AgentRef>,
) -> BTreeMap<AgentRef, String> {
    let all: BTreeSet<_> = agents.into_iter().collect();
    let real: BTreeSet<&str> = all.iter().map(|one| one.agent.as_str()).collect();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut names = BTreeMap::new();
    for agent in all {
        let plain = agent.agent.as_str();
        let mut name = plain.to_owned();
        let mut number = 2;
        while used.contains(&name) || (name != plain && real.contains(name.as_str())) {
            name = format!("{plain}-{number}");
            number += 1;
        }
        names.insert(agent.clone(), format!("{BEGIN}{name}"));
        used.insert(name);
    }
    names
}

/// The labels of agents that a work item has.
pub(super) fn of_agents<'a>(
    lists: &'a Lists,
    item: &'a WorkItem,
) -> impl Iterator<Item = &'a murmur_plane::Label> {
    let labels = lists.labels.iter();
    labels.filter(|label| label.name.starts_with(BEGIN) && item.labels.contains(&label.id))
}

/// The agent that somebody named by setting a label in Plane.
pub(super) fn wish(label: &murmur_plane::Label) -> Option<Label> {
    label.name.strip_prefix(BEGIN)?.parse().ok()
}

pub(super) fn find(lists: &Lists, name: &str) -> Option<Id> {
    let found = lists.labels.iter().find(|label| label.name == name);
    found.map(|label| label.id)
}

/// All labels that a work item should have: those of others as they are, and of
/// murmur's only these.
pub(super) fn wanted(
    lists: &Lists,
    item: &WorkItem,
    agent: Option<Id>,
    review: Option<Id>,
) -> Vec<Id> {
    let is_own = |id: &Id| {
        let mut labels = lists.labels.iter();
        labels.any(|one| one.id == *id && (one.name.starts_with(BEGIN) || one.name == REVIEW))
    };
    let others = item.labels.iter().copied().filter(|id| !is_own(id));
    others.chain(agent).chain(review).collect()
}

pub(super) fn is_same(a: &[Id], b: &[Id]) -> bool {
    a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
}

#[cfg(test)]
mod tests {
    use murmur_core::MachineId;

    use super::*;

    #[test]
    fn every_agent_has_a_label_of_its_own() {
        let agent = |machine: u8, name: &str| AgentRef {
            machine: MachineId([machine; 32]),
            agent: name.parse().unwrap(),
        };
        let all = [
            agent(2, "api"),
            agent(1, "api"),
            agent(3, "api"),
            // This one is really called like that.
            agent(9, "api-2"),
            agent(1, "web"),
        ];
        let names = names(&all);
        let of = |at: usize| names[&all[at]].as_str();
        assert_eq!(of(1), "murmur/api");
        assert_eq!(of(0), "murmur/api-3");
        assert_eq!(of(2), "murmur/api-4");
        assert_eq!(of(3), "murmur/api-2");
        assert_eq!(of(4), "murmur/web");
        let unique: BTreeSet<_> = names.values().collect();
        assert_eq!(unique.len(), all.len());
        // The order in which they are told does not matter.
        assert_eq!(super::names(all.iter().rev()), names);
    }
}
