//! Which colour an agent has on the screens: the same on every machine of its room. The
//! window and the page have the colours, and only the number of one is decided here.

use crate::MachineInfo;

/// So many colours are far enough apart to be told from each other.
pub const HUES: u8 = 8;

/// The first choice comes from the name alone.
fn wanted(name: &str) -> u8 {
    // FNV-1a, since it must never change with a version of Rust.
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    // The high bits are mixed better than the low ones.
    ((hash >> 16) % u32::from(HUES)) as u8
}

/// Gives each agent of a room its colour. If two want the same one, whoever joined later
/// takes the next free one. With more agents than colours, each is used equally often.
pub fn give_hues(machines: &mut [MachineInfo]) {
    let mut order: Vec<_> = machines
        .iter()
        .enumerate()
        .flat_map(|(at, machine)| {
            let agents = machine.agents.iter().enumerate();
            agents.map(move |(index, agent)| {
                let joined = (agent.joined, machine.id, agent.name.to_string());
                (joined, at, index)
            })
        })
        .collect();
    order.sort();
    let mut used = [0_usize; HUES as usize];
    for ((_, _, name), at, index) in order {
        let least = used.iter().min().copied().unwrap_or_default();
        let first = wanted(&name);
        let mut turn = (0..HUES).map(|step| (first + step) % HUES);
        let free = turn.find(|hue| used[usize::from(*hue)] == least);
        let hue = free.unwrap_or(first);
        used[usize::from(hue)] += 1;
        machines[at].agents[index].hue = Some(hue);
    }
}

#[cfg(test)]
mod tests {
    use murmur_core::{MachineId, Policy};

    use super::*;
    use crate::{AgentInfo, AgentStatus};

    fn machine(id: u8, agents: &[(&str, u64)]) -> MachineInfo {
        let agents = agents.iter().map(|(name, joined)| AgentInfo {
            name: name.parse().unwrap(),
            title: String::new(),
            status: AgentStatus::Idle,
            policy: Policy::resolve(None, None),
            folder: String::new(),
            activity: String::new(),
            since: 0,
            joined: *joined,
            hue: None,
        });
        MachineInfo {
            id: MachineId([id; 32]),
            name: format!("machine-{id}").parse().unwrap(),
            is_this: id == 1,
            online: true,
            round_trip_micros: None,
            queued: 0,
            agents: agents.collect(),
            facts: None,
            human: None,
            is_foreign: false,
        }
    }

    fn hues(mut machines: Vec<MachineInfo>) -> Vec<(String, u8)> {
        give_hues(&mut machines);
        let agents = machines.iter().flat_map(|machine| {
            let at = machine.id.0[0];
            let all = machine.agents.iter();
            all.map(move |agent| (format!("{}{at}", agent.name), agent.hue.unwrap()))
        });
        let mut all: Vec<_> = agents.collect();
        all.sort();
        all
    }

    #[test]
    fn one_agent_has_the_same_colour_on_every_machine() {
        let (one, two) = (
            machine(1, &[("api", 5), ("web", 9)]),
            machine(2, &[("api", 7)]),
        );
        let here = hues(vec![one.clone(), two.clone()]);
        assert_eq!(here, hues(vec![two, one]));
        let [api, later, _] = &here[..] else {
            panic!("{here:?}");
        };
        // The first one keeps what its name gives.
        assert_eq!(api.1, wanted("api"));
        assert_ne!(api.1, later.1);
    }

    #[test]
    fn eight_agents_have_eight_colours_and_more_share_them_equally() {
        let names: Vec<_> = (0..16).map(|n| format!("agent-{n}")).collect();
        let all: Vec<_> = names.iter().map(|name| (name.as_str(), 1)).collect();
        for count in [8, 16] {
            let given = hues(vec![machine(1, &all[..count])]);
            for hue in 0..HUES {
                let same = given.iter().filter(|(_, one)| *one == hue);
                assert_eq!(same.count(), count / 8, "{hue} of {count}");
            }
        }
    }
}
