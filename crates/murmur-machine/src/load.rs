//! Which processes use the most, and which belong to an agent.

use std::collections::{HashMap, HashSet};

use murmur_core::Label;
use murmur_proto::{AgentLoad, Process};

/// Shown for each of CPU and memory.
const MOST: usize = 10;

#[derive(Debug, Clone)]
pub(crate) struct Raw {
    pub id: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
}

/// The busiest processes, and the sum for each agent. An agent is given by the
/// process of its Claude, and has everything that this one started.
pub(crate) fn sort(raw: &[Raw], claudes: &[(u32, Label)]) -> (Vec<Process>, Vec<AgentLoad>) {
    let parents: HashMap<u32, u32> = raw
        .iter()
        .filter_map(|one| Some((one.id, one.parent?)))
        .collect();
    let owners: HashMap<u32, &Label> = claudes.iter().map(|(id, agent)| (*id, agent)).collect();
    let owner = |id: u32| {
        let mut seen = HashSet::new();
        let mut now = Some(id);
        // A number that is used again could make a ring.
        while let Some(id) = now.filter(|id| seen.insert(*id)) {
            if let Some(agent) = owners.get(&id) {
                return Some((*agent).clone());
            }
            now = parents.get(&id).copied();
        }
        None
    };
    let owned: Vec<_> = raw.iter().map(|one| (one, owner(one.id))).collect();

    let mut sums: Vec<(Label, f32, u64, u32)> = Vec::new();
    for (one, agent) in &owned {
        let Some(agent) = agent else { continue };
        match sums.iter_mut().find(|(known, ..)| known == agent) {
            Some((_, cpu, memory, count)) => {
                *cpu += one.cpu;
                *memory += one.memory;
                *count += 1;
            }
            None => sums.push((agent.clone(), one.cpu, one.memory, 1)),
        }
    }
    sums.sort_by(|one, other| one.0.cmp(&other.0));
    let agents = sums
        .into_iter()
        .map(|(agent, cpu, memory, processes)| AgentLoad {
            agent,
            cpu: crate::tenths(cpu),
            memory,
            processes,
        });

    let mut order: Vec<usize> = (0..owned.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(owned[*at].0.memory));
    let mut chosen: HashSet<usize> = order.iter().take(MOST).copied().collect();
    order.sort_by(|one, other| owned[*other].0.cpu.total_cmp(&owned[*one].0.cpu));
    chosen.extend(order.iter().take(MOST));
    let busiest = order.into_iter().filter(|at| chosen.contains(at));
    let processes = busiest.map(|at| {
        let (one, agent) = &owned[at];
        Process {
            id: one.id,
            name: one.name.clone(),
            cpu: crate::tenths(one.cpu),
            memory: one.memory,
            agent: agent.clone(),
        }
    });
    (processes.collect(), agents.collect())
}
