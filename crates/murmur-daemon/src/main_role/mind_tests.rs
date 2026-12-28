//! Sleep, and what this machine does not forget.

use murmur_core::Label;
use murmur_proto::RoleFacts;

use super::*;

const MINUTE: Duration = Duration::from_secs(60);

fn id(n: u8) -> MachineId {
    MachineId([n; 32])
}

fn choice(sequence: u64) -> EntryId {
    EntryId {
        author: id(1),
        sequence,
    }
}

/// A main machine that serves, and looked for the last time so long ago.
fn serving(steady: Duration, wall: Duration) -> (Mind, Instant) {
    // Later than the real time, since it cannot go back far after a boot.
    let start = Instant::now();
    let mind = Mind {
        up: Some(start),
        net: Some(start),
        last: Some((start, now() - wall.as_millis() as u64)),
        serves: Some(Some(choice(1))),
        asked: true,
        tracks: BTreeMap::from([(id(2), Track::new(start))]),
        ..Mind::default()
    };
    (mind, start + steady)
}

#[test]
fn whoever_slept_begins_again() {
    let timing = Timing::default();
    // The steady clock stands still during sleep on some systems.
    for (steady, wall) in [(MINUTE / 2, 60 * MINUTE), (60 * MINUTE, 60 * MINUTE)] {
        let (mut mind, now) = serving(steady, wall);
        mind.wake(&timing, now);
        assert_eq!(mind.serves, None, "another one may have the page");
        assert_eq!(mind.up(now), Duration::ZERO);
        assert_eq!(mind.own_net(now), Some(Duration::ZERO));
        assert!(mind.tracks.is_empty() && !mind.asked);

        let (mut mind, now) = serving(steady, wall);
        mind.stands_in = Some(choice(1));
        mind.wake(&timing, now);
        assert!(mind.serves.is_some(), "the main machine will say so");
    }
}

#[test]
fn a_nap_or_a_clock_that_was_set_back_changes_nothing() {
    for wall in [MINUTE, Duration::ZERO] {
        let (mut mind, now) = serving(MINUTE, wall);
        mind.last = mind.last.map(|(at, then)| match wall.is_zero() {
            true => (at, then + 90 * 60_000),
            false => (at, then),
        });
        mind.wake(&Timing::default(), now);
        assert!(mind.serves.is_some());
        assert_eq!(mind.up(now), MINUTE);
        assert!(mind.asked && !mind.tracks.is_empty());
    }
}

/// `alpha` with one other machine, and the latest choice.
fn around(sequence: u64, main: u8, order: &[u8], other: Reach) -> Around {
    let name = |n: u8| -> Label { format!("m{n}").parse().unwrap() };
    let order = order.iter().map(|n| id(*n)).collect();
    let main = MainChoice {
        page: true,
        main: id(main),
        order,
    };
    let names = [1, 2].map(|n| (id(n), name(n)));
    Around::of(
        id(1),
        names.into(),
        (choice(sequence), main),
        (id(2), other),
    )
}

#[test]
fn only_what_the_human_accepted_ends_that_somebody_stands_in() {
    const NONE: [u64; 0] = [];
    let mut mind = Mind {
        asked: true,
        ..Mind::default()
    };
    let learn = |mind: &mut Mind, sequence, main, order: &[u8], is_given| {
        let mut around = around(sequence, main, order, Reach::Gone);
        around.is_given = is_given;
        mind.learn(&around);
        mind.same.iter().map(|id| id.sequence).collect::<Vec<_>>()
    };
    assert_eq!(learn(&mut mind, 1, 1, &[], false), NONE);
    assert_eq!(learn(&mut mind, 2, 1, &[2], false), [1], "another order");
    assert_eq!(learn(&mut mind, 3, 1, &[2], false), [1, 2], "said again");
    // Somebody took it, and whoever stands in insisted.
    assert_eq!(learn(&mut mind, 4, 2, &[], false), NONE);
    assert_eq!(learn(&mut mind, 5, 1, &[2], false), [1, 2, 3]);
    assert!(mind.asked);
    // The role was given back, though the request arrives only then.
    assert_eq!(learn(&mut mind, 6, 1, &[2], false), [1, 2, 3, 5]);
    assert_eq!(learn(&mut mind, 6, 1, &[2], true), NONE);
    assert!(!mind.asked);
    assert_eq!(learn(&mut mind, 6, 1, &[2], false), NONE, "it was closed");
    assert_eq!(learn(&mut mind, 7, 1, &[], false), [6]);
}

#[test]
fn a_machine_that_was_just_lost_still_counts_as_serving() {
    let timing = Timing::default();
    let start = Instant::now();
    let facts = |serving| {
        Reach::Direct(Some(RoleFacts {
            able: true,
            serving,
            under: serving.then_some(choice(1)),
            ..RoleFacts::default()
        }))
    };
    let mut mind = Mind::default();
    let mut hear = |reach: Reach, at: Duration| {
        mind.hear(&around(1, 1, &[], reach), &timing, start + at);
        mind.seen(start + at)[&id(2)]
    };
    let seen = hear(facts(true), Duration::ZERO);
    assert!(seen.is_good && seen.serves.is_some());
    // A new connection that said nothing yet changes nothing.
    let seen = hear(Reach::Silent, MINUTE);
    assert!(seen.is_good && seen.lasts == MINUTE);
    let seen = hear(Reach::Gone, MINUTE);
    assert!(!seen.is_good && seen.serves.is_some());
    assert!(hear(Reach::Gone, 3 * MINUTE).serves.is_none());
    hear(facts(true), 4 * MINUTE);
    let seen = hear(facts(false), 4 * MINUTE);
    assert!(seen.is_good && seen.serves.is_none(), "it says so itself");
    assert!(!hear(Reach::Direct(None), 5 * MINUTE).is_good, "too old");
}

#[test]
fn whoever_is_connected_and_silent_is_waited_for() {
    let timing = Timing::default();
    let start = Instant::now();
    let says = || Reach::Direct(Some(RoleFacts::default()));
    let is_settled = |second: Reach, third: Reach, after: Duration| {
        let mut around = around(1, 1, &[], second);
        around.others.insert(id(3), third);
        let mut mind = Mind::default();
        mind.hear(&around, &timing, start);
        mind.is_settled(&around, &timing, start + after)
    };
    assert!(is_settled(says(), says(), Duration::ZERO));
    assert!(is_settled(Reach::Direct(None), says(), Duration::ZERO));
    // One that nobody reaches may be known to the other.
    assert!(!is_settled(Reach::Gone, says(), Duration::ZERO));
    assert!(is_settled(Reach::Gone, says(), timing.look));
    // It may be the one that stands in.
    assert!(!is_settled(Reach::Silent, says(), 60 * MINUTE));
}
