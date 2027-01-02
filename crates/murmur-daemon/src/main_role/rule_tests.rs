//! Every case of who serves the page, without a network or a clock.

use super::*;

const TIMING: Timing = Timing {
    look: secs(30),
    terminal_away: secs(60),
    missing: secs(120),
    lead_takes: secs(180),
    lead_settles: secs(10),
    lead_stuck: secs(3_600),
    asleep: secs(120),
    own_net: secs(60),
    calm: secs(300),
    role_request: secs(600),
    report_in: secs(60),
    start_silent: secs(90),
    window_silent: secs(600),
    window_opens: secs(30),
    reclaim: secs(60),
    permission: secs(600),
    give_back: secs(1_800),
    silent: secs(60),
    task_news: secs(120),
    news: secs(600),
    forgotten: secs(600),
    pin_kept: secs(600),
    backup: Duration::from_secs(24 * 60 * 60),
    plane: crate::PlaneTiming::USUAL,
};

const fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

const fn id(n: u8) -> MachineId {
    MachineId([n; 32])
}

const fn choice(sequence: u64) -> EntryId {
    EntryId {
        author: id(1),
        sequence,
    }
}

const MAIN: u8 = 1;
const SECOND: u8 = 2;
const THIRD: u8 = 3;
/// The present choice, and the one before.
const NOW: Under = Some(choice(9));
const BEFORE: Under = Some(choice(5));

/// Reachable for this many seconds, and not serving.
fn here(lasts: u64) -> Seen {
    Seen {
        is_good: true,
        lasts: secs(lasts),
        serves: None,
    }
}

fn gone(lasts: u64) -> Seen {
    Seen {
        is_good: false,
        ..here(lasts)
    }
}

impl Seen {
    fn serving(self, under: Under, lasts: u64) -> Self {
        Self {
            serves: Some((under, secs(lasts))),
            ..self
        }
    }
}

struct Case {
    own: u8,
    others: Vec<(u8, Seen)>,
    serves: Option<Under>,
    net: Option<u64>,
    settled: bool,
    page: bool,
    wanted: bool,
    choice: Under,
    same: BTreeSet<EntryId>,
}

fn case(own: u8, others: &[(u8, Seen)]) -> Case {
    Case {
        own,
        others: others.to_vec(),
        serves: None,
        net: Some(1000),
        settled: true,
        page: true,
        wanted: false,
        choice: NOW,
        same: BTreeSet::new(),
    }
}

impl Case {
    fn serves(mut self, under: Under) -> Self {
        self.serves = Some(under);
        self
    }

    fn view<T>(&self, look: impl FnOnce(View<'_>) -> T) -> T {
        let others = self.others.iter().map(|(n, seen)| (id(*n), *seen));
        look(View {
            timing: &TIMING,
            own: id(self.own),
            order: &[id(MAIN), id(SECOND), id(THIRD)],
            choice: self.choice,
            same: &self.same,
            page: self.page,
            wanted: self.wanted,
            others: &others.collect(),
            own_net: self.net.map(secs),
            is_settled: self.settled,
            serves: self.serves,
        })
    }

    fn part(&self) -> Part {
        self.view(|view| view.part())
    }

    fn asks(&self, up: u64) -> bool {
        self.view(|view| view.may_ask(secs(up)))
    }
}

const SERVE: Part = Part::Serve {
    under: NOW,
    is_sure: true,
};
const UNSURE: Part = Part::Serve {
    under: NOW,
    is_sure: false,
};

#[test]
fn another_one_stands_in_only_after_a_while() {
    let (second, third) = (here(900), here(900));
    for (seconds, part) in [(0, Part::Idle), (119, Part::Idle), (120, SERVE)] {
        let next = case(SECOND, &[(MAIN, gone(seconds)), (THIRD, third)]);
        assert_eq!(next.part(), part, "{seconds}");
        let last = case(THIRD, &[(MAIN, gone(seconds)), (SECOND, second)]);
        assert_eq!(last.part(), Part::Idle, "the second one is there");
    }
    let both = [(MAIN, gone(500)), (SECOND, gone(119))];
    assert_eq!(case(THIRD, &both).part(), Part::Idle);
    let both = [(MAIN, gone(500)), (SECOND, gone(120))];
    assert_eq!(case(THIRD, &both).part(), SERVE);
}

/// A page that was just lost may still be there for a phone.
#[test]
fn nobody_steps_in_while_somebody_serves_or_just_did() {
    for third in [here(900), gone(20)] {
        let others = [(MAIN, gone(900)), (THIRD, third.serving(NOW, 700))];
        assert_eq!(case(SECOND, &others).part(), Part::Idle);
    }
}

#[test]
fn a_machine_that_cannot_tell_judges_nobody() {
    let mut alone = case(SECOND, &[(MAIN, gone(900)), (THIRD, gone(900))]);
    for (net, part) in [
        (None, Part::Idle),
        (Some(59), Part::Idle),
        (Some(60), SERVE),
    ] {
        alone.net = net;
        assert_eq!(alone.part(), part, "{net:?}");
    }
    // It keeps the page if it has it, which does no harm.
    alone.net = None;
    assert_eq!(alone.serves(NOW).part(), SERVE);
}

#[test]
fn a_main_machine_that_returns_leaves_the_page_where_it_is() {
    let standing_in = here(20).serving(NOW, 900);
    let mut back = case(MAIN, &[(SECOND, standing_in), (THIRD, here(20))]);
    assert_eq!(back.part(), Part::Idle);
    assert_eq!(back.view(|view| view.stand_in()), Some(id(SECOND)));
    let stays = case(SECOND, &[(MAIN, here(900)), (THIRD, here(900))]);
    assert_eq!(stays.serves(NOW).part(), SERVE);

    // It asks once both were there for five minutes.
    assert!(!back.asks(900), "the other one was seen for 20 seconds");
    back.others[0].1.lasts = secs(300);
    assert!(!back.asks(299));
    assert!(back.asks(300));
    let second = case(SECOND, &[(MAIN, here(900).serving(NOW, 900))]);
    assert!(!second.asks(900), "it is not the main machine");
}

#[test]
fn a_main_machine_resumes_if_nobody_stands_in() {
    let mut back = case(MAIN, &[(SECOND, gone(20)), (THIRD, here(20))]);
    assert_eq!(back.part(), SERVE);
    // It does not know yet.
    back.settled = false;
    assert_eq!(back.part(), UNSURE);
    // Whoever stood in was lost only just now, or for good.
    let lost = gone(119).serving(NOW, 900);
    assert_eq!(case(MAIN, &[(SECOND, lost)]).part(), Part::Idle);
    assert_eq!(case(MAIN, &[(SECOND, gone(120))]).part(), SERVE);
    // It gave the page up.
    assert_eq!(case(MAIN, &[(SECOND, here(900))]).part(), SERVE);
}

/// Neither was gone, so nobody has to be asked.
#[test]
fn after_a_split_the_first_in_the_order_keeps_the_page() {
    let first = case(MAIN, &[(SECOND, here(1).serving(NOW, 900))]).serves(NOW);
    assert_eq!(first.part(), SERVE);
    assert!(!first.asks(9000));
    for (seconds, part) in [(29, SERVE), (30, Part::Idle)] {
        let main = here(900).serving(NOW, seconds);
        let second = case(SECOND, &[(MAIN, main), (THIRD, here(900))]);
        assert_eq!(second.serves(NOW).part(), part, "{seconds}");
    }
    let both = [(MAIN, gone(900)), (THIRD, here(900).serving(NOW, 900))];
    assert_eq!(case(SECOND, &both).serves(NOW).part(), SERVE);
    let both = [(MAIN, gone(900)), (SECOND, here(900).serving(NOW, 900))];
    assert_eq!(case(THIRD, &both).serves(NOW).part(), Part::Idle);
}

#[test]
fn a_new_choice_moves_the_page_without_a_gap() {
    let old = here(900).serving(BEFORE, 900);
    // The chosen one does not wait for the other to stop.
    let chosen = case(MAIN, &[(SECOND, old), (THIRD, here(900))]);
    assert_eq!(chosen.part(), SERVE);
    let leaving = |main| case(SECOND, &[(MAIN, main), (THIRD, here(900))]).serves(BEFORE);
    let until_then = Part::Serve {
        under: BEFORE,
        is_sure: true,
    };
    assert_eq!(leaving(here(900)).part(), until_then);
    assert_eq!(leaving(gone(119)).part(), until_then);
    assert_eq!(leaving(here(900).serving(NOW, 0)).part(), Part::Idle);
    // It cannot start its page, or went away.
    assert_eq!(leaving(gone(120)).part(), SERVE);
    // A third one does not get in between.
    let third = case(THIRD, &[(MAIN, gone(900)), (SECOND, old)]);
    assert_eq!(third.part(), Part::Idle);
}

/// Otherwise changing who stands in would give the role back unasked.
#[test]
fn another_order_changes_nothing_for_whoever_stands_in() {
    let same = || BTreeSet::from([choice(5)]);
    let standing_in = here(900).serving(BEFORE, 900);
    let mut main = case(MAIN, &[(SECOND, standing_in)]);
    main.same = same();
    assert_eq!(main.part(), Part::Idle);
    let mut second = case(SECOND, &[(MAIN, here(900))]).serves(BEFORE);
    second.same = same();
    assert_eq!(second.part(), SERVE);
}

#[test]
fn without_a_choice_everything_stays_as_it_was() {
    for own in [MAIN, SECOND, THIRD] {
        let mut old = case(own, &[]);
        old.choice = None;
        old.net = None;
        assert_eq!(old.part(), Part::Idle, "nobody wanted a page there");
        old.wanted = true;
        let page = Part::Serve {
            under: None,
            is_sure: true,
        };
        assert_eq!(old.part(), page);
    }
}

#[test]
fn a_page_that_was_turned_off_is_off_everywhere() {
    for own in [MAIN, SECOND, THIRD] {
        let mut off = case(own, &[(MAIN, gone(900)), (SECOND, gone(900))]).serves(NOW);
        off.page = false;
        assert_eq!(off.part(), Part::Off);
        assert!(!off.asks(9000));
    }
    assert_eq!(case(4, &[]).serves(NOW).part(), Part::Off, "it was removed");
}

#[test]
fn the_page_stays_where_the_phones_are() {
    let desk = (0, 1, true, id(1));
    let laptop = (1, 1, false, id(2));
    let server = (3, 2, false, id(3));
    let better = |a: (usize, usize, bool, MachineId), b: (usize, usize, bool, MachineId)| {
        rank(a.0, a.1, a.2, a.3) > rank(b.0, b.1, b.2, b.3)
    };
    assert!(better(laptop, desk));
    assert!(better(server, laptop));
    assert!(better(desk, (0, 1, false, id(0))));
    assert!(better((0, 1, false, id(1)), (0, 1, false, id(2))));
}
