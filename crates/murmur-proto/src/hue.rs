//! Which colour an agent has on the screens: the same on every machine of its room. The
//! window and the page have the colours, and only the number of one is decided here.

use crate::MachineInfo;

/// So many colours are far enough apart to be told from each other.
pub const HUES: u8 = 8;

/// The first choice, which comes from the name alone.
pub fn usual_hue(name: &str) -> u8 {
    // FNV-1a, since it must never change with a version of Rust.
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    // The high bits are mixed better than the low ones.
    ((hash >> 16) % u32::from(HUES)) as u8
}

/// The colour for an agent that joins: its usual one, or the next that nobody had. `present`
/// has the colours of all agents that are there. `used` has also those of agents that left,
/// the one that was given up last at the end. Only if all were used, one of them is used
/// again: the one that fewest have now, and of these the one that was given up first.
pub fn pick_hue(name: &str, present: &[u8], used: &[u8]) -> u8 {
    let first = usual_hue(name);
    let turn = (0..HUES).map(|step| (first + step) % HUES);
    let rank = |hue: &u8| {
        let have = present.iter().filter(|one| *one == hue).count();
        let place = used.iter().position(|one| one == hue);
        (have, place.map_or(0, |place| place + 1))
    };
    turn.min_by_key(rank).unwrap_or(first)
}

/// An older murmur does not say which colours its agents have. Then each gets its usual one,
/// so that all screens still agree.
pub fn give_hues(machines: &mut [MachineInfo]) {
    let agents = machines.iter_mut().flat_map(|machine| &mut machine.agents);
    for agent in agents {
        agent
            .hue
            .get_or_insert_with(|| usual_hue(agent.name.as_str()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_colour_comes_first_and_then_the_next_free_one() {
        let usual = usual_hue("api");
        assert_eq!(pick_hue("api", &[], &[]), usual);
        assert_eq!(pick_hue("api", &[usual], &[usual]), (usual + 1) % HUES);
        // An agent that left still holds it.
        assert_eq!(pick_hue("api", &[], &[usual]), (usual + 1) % HUES);
    }

    #[test]
    fn a_colour_is_used_again_only_when_all_are_taken() {
        let used = [3, 1, 0, 2, 4, 5, 6, 7];
        assert_eq!(pick_hue("api", &[0, 2, 4, 5, 6, 7], &used), 3);
        // With more agents than colours, each is used equally often.
        let mut present = Vec::new();
        for n in 0..24 {
            present.push(pick_hue(&format!("agent-{n}"), &present, &used));
        }
        for hue in 0..HUES {
            assert_eq!(present.iter().filter(|one| **one == hue).count(), 3);
        }
    }
}
