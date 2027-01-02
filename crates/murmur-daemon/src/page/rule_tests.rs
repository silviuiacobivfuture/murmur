use super::*;

const GONE: Duration = Duration::from_secs(10);
const OWN: MachineId = MachineId([1; 32]);
const OTHER: MachineId = MachineId([2; 32]);
const THIRD: MachineId = MachineId([3; 32]);

fn seat(id: MachineId, serves: Option<u64>) -> Seat {
    Seat {
        id,
        good: true,
        serves,
        rank: PageRank::default(),
    }
}

fn picks(machine: Option<MachineId>) -> PageChoice {
    PageChoice {
        machine,
        ..PageChoice::default()
    }
}

/// What `own` does, after nobody served for `quiet` seconds.
fn part(choice: &PageChoice, own: Seat, others: &[Seat], quiet: u64) -> Part {
    let view = View {
        choice,
        own,
        others,
        is_steady: false,
        quiet: Duration::from_secs(quiet),
        gone: GONE,
    };
    view.part()
}

#[test]
fn one_machine_serves_at_once_and_an_open_page_stays() {
    let auto = picks(None);
    assert_eq!(part(&auto, seat(OWN, None), &[], 0), Part::Serve);
    let other = seat(OTHER, None);
    assert_eq!(part(&auto, seat(OWN, Some(5)), &[other], 0), Part::Serve);
    assert_eq!(
        part(&auto, seat(OWN, None), &[seat(OTHER, Some(5))], 99),
        Part::Lead
    );
    let off = PageChoice {
        on: false,
        ..picks(None)
    };
    assert_eq!(part(&off, seat(OWN, Some(5)), &[], 99), Part::Off);
}

#[test]
fn when_it_is_gone_the_best_one_takes_over_and_the_next_one_waits_for_it() {
    let auto = picks(None);
    let gone = Seat {
        good: false,
        ..seat(OTHER, Some(5))
    };
    let third = seat(THIRD, None);
    let own = seat(OWN, None);
    assert_eq!(part(&auto, own, &[gone, third], 9), Part::Lead);
    assert_eq!(part(&auto, own, &[gone, third], 10), Part::Serve);
    // The other one sees a better one, and waits for it. If that one does not begin, it does.
    let view = |quiet| part(&auto, third, &[gone, own], quiet);
    assert_eq!(view(10), Part::Lead);
    assert_eq!(view(15), Part::Serve);
}

#[test]
fn the_best_one_stays_where_it_is_and_is_reached_by_most() {
    let with = |id, portable, reaches, up| Seat {
        rank: PageRank {
            since: 0,
            portable,
            reaches,
            up,
        },
        ..seat(id, None)
    };
    let laptop = with(OWN, true, 5, 1);
    let desk = with(OTHER, false, 1, 9);
    let home = with(THIRD, false, 2, 9);
    let mut all = [laptop, desk, home];
    all.sort_by_key(rank);
    assert_eq!(all.map(|seat| seat.id), [THIRD, OTHER, OWN]);
    let longer = with(OWN, false, 2, 3);
    assert!(rank(&longer) < rank(&home));
}

#[test]
fn of_two_that_serve_after_a_split_all_choose_the_same() {
    let auto = picks(None);
    let (early, late) = (seat(OWN, Some(5)), seat(OTHER, Some(6)));
    assert_eq!(part(&auto, early, &[late], 0), Part::Serve);
    assert_eq!(part(&auto, late, &[early], 0), Part::Lead);
    // A laptop gives way, also if it had the page first.
    let carried = Seat {
        rank: PageRank {
            portable: true,
            ..PageRank::default()
        },
        ..early
    };
    assert_eq!(part(&auto, carried, &[late], 0), Part::Lead);
    assert_eq!(part(&auto, late, &[carried], 0), Part::Serve);
}

#[test]
fn the_machine_that_the_human_picked_gets_the_page() {
    let choice = picks(Some(OTHER));
    let (other, serving) = (seat(OTHER, None), seat(OTHER, Some(9)));
    // Until it has the page, this one keeps it.
    assert_eq!(part(&choice, seat(OWN, Some(5)), &[other], 0), Part::Serve);
    assert_eq!(part(&choice, seat(OWN, Some(5)), &[serving], 0), Part::Lead);
    // It is away, so another one serves until it is back.
    let away = Seat {
        good: false,
        ..other
    };
    assert_eq!(part(&choice, seat(OWN, None), &[away], 10), Part::Serve);
    // It is there and does not begin.
    assert_eq!(part(&choice, seat(OWN, None), &[other], 19), Part::Lead);
    assert_eq!(part(&choice, seat(OWN, None), &[other], 20), Part::Serve);
    // On the picked one itself: at once if nobody serves, else once it stays.
    let own = picks(Some(OWN));
    let others = [serving];
    let view = |is_steady| View {
        choice: &own,
        own: seat(OWN, None),
        others: &others,
        is_steady,
        quiet: Duration::ZERO,
        gone: GONE,
    };
    assert_eq!(part(&own, seat(OWN, None), &[other], 0), Part::Serve);
    assert_eq!(view(false).part(), Part::Lead);
    assert_eq!(view(true).part(), Part::Serve);
}

#[test]
fn a_machine_that_may_not_serve_never_does() {
    let never = PageChoice {
        never: vec![OWN],
        ..picks(Some(OWN))
    };
    for (serves, others) in [
        (None, vec![]),
        (Some(5), vec![]),
        (None, vec![seat(OTHER, None)]),
    ] {
        assert_eq!(part(&never, seat(OWN, serves), &others, 999), Part::Lead);
    }
    // And the others do not count one that serves all the same.
    let others = [seat(OWN, Some(1))];
    assert_eq!(part(&never, seat(OTHER, None), &others, 10), Part::Serve);
}
