//! Whole groups of machines in one test, see `floor_world.rs`.

#[path = "floor_world.rs"]
mod world;

use murmur_proto::SoundWhy;

use self::world::*;
use super::*;

/// All learn of it within half a second, in any order.
fn tell_all(world: &mut World, call: SoundCall) {
    for machine in 0..world.floors.len() {
        let at = 10_000 + world.dice.roll(500);
        world.at(at, machine, What::Learns(call));
    }
}

#[test]
fn exactly_one_plays_whatever_crosses_on_the_way() {
    for seed in 1..=4_000 {
        let count = 2 + (seed % 3) as usize;
        let mut world = World::new(count, seed);
        for machine in 0..count {
            // Often used within moments of each other.
            world.used[machine] = Some(9_000 + world.dice.roll(1_500));
        }
        tell_all(&mut world, call(1, SoundKind::Needs));
        world.run();
        assert_eq!(world.played.len(), 1, "seed {seed}: {:?}", world.played);
        let took = world.played[0].0 - 10_000;
        assert!(took < 4_000, "seed {seed}: after {took}");
    }
}

/// Without anything in between, it is the one that was used last.
#[test]
fn the_one_that_was_used_last_plays_also_if_it_never_heard_of_it() {
    for seed in 1..=2_000 {
        let mut world = World::new(3, seed);
        world.used = vec![Some(1_000), Some(9_000), Some(5_000)];
        world.at(10_000, 0, What::Learns(call(1, SoundKind::Needs)));
        world.run();
        let who: Vec<_> = world.played.iter().map(|(_, who, _)| *who).collect();
        assert_eq!(who, [1], "seed {seed}");
    }
}

#[test]
fn a_machine_that_cannot_play_or_does_not_answer_is_passed_over() {
    for seed in 1..=2_000 {
        let mut world = World::new(3, seed);
        world.used = vec![Some(1_000), None, Some(9_000)];
        // It was used last, and its lid was closed a moment ago.
        world.asleep[2] = true;
        tell_all(&mut world, call(1, SoundKind::Needs));
        world.run();
        let who: Vec<_> = world.played.iter().map(|(_, who, _)| *who).collect();
        assert_eq!(who, [0], "seed {seed}");
    }
}

#[test]
fn one_that_cannot_play_tells_those_that_never_heard_of_it() {
    for seed in 1..=1_000 {
        let mut world = World::new(3, seed);
        world.used = vec![None, Some(1_000), Some(9_000)];
        world.at(10_000, 0, What::Learns(call(1, SoundKind::Needs)));
        world.run();
        let who: Vec<_> = world.played.iter().map(|(_, who, _)| *who).collect();
        assert_eq!(who, [2], "seed {seed}");
    }
}

/// The two at the ends know nothing of each other.
#[test]
fn a_chain_of_machines_still_plays_once() {
    for seed in 1..=4_000 {
        let mut world = World::new(3, seed);
        world.cut(0, 2);
        for machine in 0..3 {
            world.used[machine] = Some(9_000 + world.dice.roll(1_500));
        }
        tell_all(&mut world, call(1, SoundKind::Needs));
        world.run();
        assert_eq!(world.played.len(), 1, "seed {seed}: {:?}", world.played);
    }
}

#[test]
fn each_half_of_a_divided_network_plays_and_neither_repeats_it_later() {
    for seed in 1..=1_000 {
        let mut world = World::new(3, seed);
        world.cut(0, 2);
        world.cut(1, 2);
        tell_all(&mut world, call(1, SoundKind::Needs));
        world.run();
        let mut who: Vec<_> = world.played.iter().map(|(_, who, _)| *who / 2).collect();
        who.sort_unstable();
        assert_eq!(who, [0, 1], "seed {seed}");
        // Together again, each hears the same thing once more over the other way.
        world.links = vec![vec![true; 3]; 3];
        for machine in 0..3 {
            world.at(40_000, machine, What::Learns(call(1, SoundKind::Needs)));
        }
        world.run();
        assert_eq!(world.played.len(), 2, "seed {seed}");
    }
}

#[test]
fn many_things_together_make_one_sound() {
    for seed in 1..=500 {
        let mut world = World::new(3, seed);
        for key in 0..50 {
            let at = 10_000 + world.dice.roll(9_000);
            let machine = world.dice.roll(3) as usize;
            world.at(at, machine, What::Learns(call(key, SoundKind::Needs)));
        }
        world.run();
        assert_eq!(world.played.len(), 1, "seed {seed}: {:?}", world.played);
    }
}

#[test]
fn what_is_more_urgent_is_heard_right_after_and_the_rest_is_not() {
    let mut world = World::new(2, 7);
    world.at(10_000, 0, What::Learns(call(1, SoundKind::Done)));
    world.at(11_000, 1, What::Learns(call(2, SoundKind::Needs)));
    world.at(13_000, 0, What::Learns(call(3, SoundKind::Files)));
    world.run();
    let kinds: Vec<_> = world
        .played
        .iter()
        .map(|(_, _, calls)| calls[0].kind)
        .collect();
    assert_eq!(kinds, [SoundKind::Done, SoundKind::Needs]);
    assert!(world.played[1].0 >= world.played[0].0 + APART);
}

#[test]
fn after_a_night_there_is_one_quiet_sound_at_most() {
    let late = |key| SoundCall {
        late: true,
        ..call(key, SoundKind::Needs)
    };
    let mut world = World::new(2, 3);
    // The other one was there, and played the first ten.
    let ten: Vec<_> = (0..10).map(|key| call(key, SoundKind::Needs)).collect();
    world.floors[1].heard(1_000, &ten);
    for key in 0..50 {
        world.at(50_000 + key * 100, 0, What::Learns(late(key)));
    }
    world.run();
    assert_eq!(world.played.len(), 1);
    let calls = &world.played[0].2;
    assert!(calls.iter().all(|call| call.late));
    assert!(calls.iter().any(|call| call.key >= 10), "it was new to all");
    // If the others played them all, there is none.
    let mut world = World::new(2, 3);
    world.floors[1].heard(1_000, &ten);
    for key in 0..10 {
        world.at(50_000, 0, What::Learns(late(key)));
    }
    world.run();
    assert!(world.played.is_empty());
}

#[test]
fn whoever_cannot_play_after_all_leaves_it_to_the_next_one() {
    let (mut one, mut two) = (Floor::default(), Floor::default());
    let rank = |machine, used| SoundRank {
        why: SoundWhy::Used,
        used,
        machine: id(machine),
    };
    let calls = [call(1, SoundKind::Needs)];
    one.want(0, &calls);
    two.want(0, &calls);
    let (number, _) = one.begin(0, rank(0, 5)).unwrap();
    let reply = two.asked(0, rank(0, 5), &calls, &[], Some(rank(1, 9)));
    assert_eq!(reply, PeerSoundsReply::Yes);
    assert_eq!(two.begin(1, rank(1, 9)), None, "the other one has its yes");
    let next = one.answered(1, number, &calls, &[(id(1), reply)]);
    let Next::Play(calls) = next else {
        panic!("{next:?}")
    };
    one.give_back(2, calls.clone());
    two.failed(2, id(0), &calls);
    let (number, _) = two.begin(3, rank(1, 9)).unwrap();
    let reply = one.asked(3, rank(1, 9), &calls, &[], None);
    assert_eq!(reply, PeerSoundsReply::Yes);
    let next = two.answered(4, number, &calls, &[(id(0), reply)]);
    assert!(matches!(next, Next::Play(_)));
}

/// It held a yes when its lid was closed, and nobody waits for it any more.
#[test]
fn a_machine_that_slept_in_its_round_does_not_play() {
    let mut floor = Floor::default();
    let calls = [call(1, SoundKind::Needs)];
    let rank = SoundRank {
        why: SoundWhy::Used,
        used: 0,
        machine: id(0),
    };
    floor.want(0, &calls);
    let (number, _) = floor.begin(0, rank).unwrap();
    let yes = [(id(1), PeerSoundsReply::Yes)];
    assert_eq!(floor.answered(3_600_000, number, &calls, &yes), Next::Wait);
}
