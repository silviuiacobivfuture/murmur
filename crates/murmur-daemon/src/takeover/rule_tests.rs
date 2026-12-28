//! Every way a request can go, without a network or a clock.

use murmur_proto::{EntryId, Role};

use super::*;

const LIMIT: Duration = Duration::from_secs(600);
const ALPHA: MachineId = MachineId([1; 32]);
const BETA: MachineId = MachineId([2; 32]);
const GAMMA: MachineId = MachineId([3; 32]);

fn place(named: MachineId, acting: MachineId, is_away: bool) -> Place {
    Place {
        named,
        acting,
        is_away,
    }
}

fn asked(holder: MachineId, to: MachineId) -> Asked {
    Asked {
        id: EntryId {
            author: GAMMA,
            sequence: 1,
        },
        role: Role::Main,
        holder,
        to,
        at: 0,
        since: 0,
        by_holder: None,
        by_receiver: None,
        by_page: Vec::new(),
        moved: None,
    }
}

fn seen(place: Place) -> Seen {
    Seen {
        place: Some(place),
        judge: None,
        age: Duration::ZERO,
        is_left: false,
        is_lost: false,
        by_page: None,
    }
}

fn open(machine: MachineId, alone: bool, is_accepted: bool) -> Stage {
    let judge = Judge { machine, alone };
    Stage::Open { judge, is_accepted }
}

#[test]
fn both_sides_or_one_page() {
    let here = seen(place(ALPHA, ALPHA, false));
    let mut request = asked(ALPHA, BETA);
    let run = |request: &Asked, by_page| {
        let seen = Seen { by_page, ..here };
        stage(request, &seen, LIMIT)
    };
    assert_eq!(run(&request, None), open(ALPHA, false, false));
    assert_eq!(run(&request, Some(true)), open(ALPHA, false, true));
    for (holder, receiver) in [(Some(true), None), (None, Some(true))] {
        (request.by_holder, request.by_receiver) = (holder, receiver);
        assert_eq!(run(&request, None), open(ALPHA, false, false));
    }
    request.by_holder = Some(true);
    assert_eq!(run(&request, None), open(ALPHA, false, true));
    // One refusal is stronger than all else.
    let over = Stage::Over(RoleEnd::Withdrawn);
    assert_eq!(run(&request, Some(false)), over);
    request.by_receiver = Some(false);
    assert_eq!(run(&request, Some(true)), over);
}

#[test]
fn an_answer_that_is_too_late_moves_nothing() {
    let mut request = asked(ALPHA, BETA);
    (request.by_holder, request.by_receiver) = (Some(true), Some(true));
    let here = seen(place(ALPHA, ALPHA, false));
    let withdrawn = Stage::Over(RoleEnd::Withdrawn);
    let judge = |machine, alone| Some(Judge { machine, alone });
    for (seen, end) in [
        (Seen { age: LIMIT, ..here }, Stage::Over(RoleEnd::Expired)),
        (
            Seen {
                is_left: true,
                ..here
            },
            withdrawn,
        ),
        (
            Seen {
                is_lost: true,
                ..here
            },
            withdrawn,
        ),
        (
            Seen {
                judge: judge(BETA, true),
                ..here
            },
            withdrawn,
        ),
        (
            Seen {
                place: None,
                ..here
            },
            Stage::Unclear,
        ),
        (
            Seen {
                place: Some(place(GAMMA, GAMMA, false)),
                ..here
            },
            Stage::Over(RoleEnd::Overtaken),
        ),
        (
            Seen {
                judge: judge(ALPHA, false),
                ..here
            },
            open(ALPHA, false, true),
        ),
    ] {
        let by_page = Some(true);
        assert_eq!(stage(&request, &Seen { by_page, ..seen }, LIMIT), end);
    }
}

/// `alpha` was chosen and `beta` stands in for it.
#[test]
fn who_is_asked_while_somebody_stands_in() {
    for is_away in [true, false] {
        let place = place(ALPHA, BETA, is_away);
        assert_eq!(place.holder(GAMMA), Some(BETA), "a third one gets it");
        assert_eq!(place.holder(ALPHA), Some(BETA), "it goes back");
        assert_eq!(place.holder(BETA), Some(ALPHA), "it stays for good");
        let judge = place.judge(ALPHA, BETA).unwrap();
        let machine = if is_away { BETA } else { ALPHA };
        assert_eq!((judge.machine, judge.alone), (machine, is_away));
        for (holder, to) in [(ALPHA, GAMMA), (GAMMA, BETA), (GAMMA, ALPHA)] {
            assert_eq!(place.judge(holder, to), None, "that is not how it is");
        }
        let judge = place.judge(BETA, GAMMA).unwrap();
        assert_eq!((judge.machine, judge.alone), (BETA, false));
    }
    assert_eq!(place(ALPHA, ALPHA, false).holder(ALPHA), None);
}

/// A program on the machine that stands in could give all other answers.
#[test]
fn without_the_holder_only_a_page_can_accept() {
    let mut request = asked(ALPHA, BETA);
    (request.by_holder, request.by_receiver) = (Some(true), Some(true));
    let alone = seen(place(ALPHA, BETA, true));
    assert_eq!(stage(&request, &alone, LIMIT), open(BETA, true, false));
    let by_page = Some(true);
    let seen = Seen { by_page, ..alone };
    assert_eq!(stage(&request, &seen, LIMIT), open(BETA, true, true));
    // The holder is back, so it has to be asked, by a new request.
    let back = Seen {
        place: Some(place(ALPHA, BETA, false)),
        judge: place(ALPHA, BETA, true).judge(ALPHA, BETA),
        ..seen
    };
    assert_eq!(
        stage(&request, &back, LIMIT),
        Stage::Over(RoleEnd::Withdrawn)
    );
}
