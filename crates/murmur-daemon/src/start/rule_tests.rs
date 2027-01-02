#![allow(clippy::unwrap_used)]

use super::*;

const MINUTE: Duration = Duration::from_secs(60);

fn id(seed: u8) -> MachineId {
    MachineId([seed; 32])
}

fn agent(name: &str) -> Candidate {
    Candidate {
        agent: name.parse().unwrap(),
        is_warm: false,
        is_busy: false,
        has_tasks: false,
        blocks: false,
    }
}

fn busy(name: &str) -> Candidate {
    Candidate {
        is_busy: true,
        ..agent(name)
    }
}

fn machine(seed: u8, may_start: bool, agents: Vec<Candidate>) -> Machine {
    Machine {
        id: id(seed),
        name: format!("m{seed}").parse().unwrap(),
        may_start,
        unready: None,
        points: 0,
        is_starting: false,
        has_failed: false,
        agents,
    }
}

fn view(own: u8, machines: Vec<Machine>) -> View {
    View {
        own: id(own),
        has_pin: true,
        is_router: false,
        pause: Pause::Over,
        claims: Vec::new(),
        mine: Own::None,
        machines,
    }
}

fn claim(seed: u8) -> Claim {
    Claim {
        machine: id(seed),
        is_old: false,
    }
}

fn takes(name: &str) -> Step {
    Step::Take(name.parse().unwrap())
}

/// However the machines look at it, exactly one of them acts. Returns which one.
fn actors(view: &View) -> Vec<(MachineId, Step)> {
    let all = view.machines.iter().map(|one| {
        let view = View {
            own: one.id,
            ..view.clone()
        };
        (one.id, view.step())
    });
    all.filter(|(_, step)| *step != Step::Wait).collect()
}

#[test]
fn the_best_machine_starts_it_and_all_agree_which_one_that_is() {
    let mut all = vec![
        machine(1, false, vec![busy("api")]),
        machine(2, true, vec![]),
        machine(3, true, vec![busy("web")]),
        machine(4, true, vec![]),
    ];
    // The same numbers: the key decides.
    let first = Step::Claim(PlaceWhy::Best);
    assert_eq!(actors(&view(1, all.clone())), [(id(2), first.clone())]);
    all[3].points = 5;
    // It may not, however good it is.
    all[0].points = 900;
    assert_eq!(actors(&view(1, all.clone())), [(id(4), first.clone())]);
    all.reverse();
    assert_eq!(actors(&view(1, all.clone())), [(id(4), first)]);
    // Claude Code is missing there.
    all[0].unready = Some(Unready::NoLogin);
    all[1].may_start = false;
    let only = Step::Claim(PlaceWhy::Only);
    assert_eq!(actors(&view(1, all)), [(id(2), only)]);
}

#[test]
fn an_agent_that_is_there_and_free_costs_nothing_and_comes_first() {
    let given = Candidate {
        has_tasks: true,
        ..agent("aaa")
    };
    let silent = Candidate {
        blocks: true,
        ..agent("aab")
    };
    let mut all = vec![
        machine(2, true, vec![given, silent, busy("aac")]),
        machine(3, false, vec![agent("web"), agent("zoo")]),
    ];
    assert_eq!(actors(&view(2, all.clone())), [(id(3), takes("web"))]);
    // One that has something else to do is not taken from it while a new one can start.
    all.pop();
    let only = Step::Claim(PlaceWhy::Only);
    assert_eq!(actors(&view(2, all.clone())), [(id(2), only)]);
    all[0].may_start = false;
    // Without that it is better than no lead.
    assert_eq!(actors(&view(2, all)), [(id(2), takes("aab"))]);
}

#[test]
fn whoever_said_it_first_starts_it_and_only_after_a_moment() {
    let all = vec![machine(2, true, vec![]), machine(3, true, vec![])];
    let mut view = view(3, all);
    view.claims = vec![claim(3), claim(2)];
    view.mine = Own::Settling;
    assert_eq!(view.step(), Step::Wait);
    view.mine = Own::Settled;
    assert_eq!(view.step(), Step::Start);
    view.mine = Own::Begun;
    assert_eq!(view.step(), Step::Wait);
    // The other one claimed later, so it leaves it.
    view.own = id(2);
    view.mine = Own::Settled;
    assert_eq!(view.step(), Step::Wait);
}

/// Each side of a split claimed. When they meet, the first one goes on, also if the other
/// one has better numbers.
#[test]
fn two_sides_of_a_split_end_with_one_start() {
    let mut all = vec![machine(2, true, vec![]), machine(3, true, vec![])];
    all[0].points = 900;
    let mut view = view(2, all);
    view.claims = vec![claim(3), claim(2)];
    view.mine = Own::Settled;
    assert_eq!(actors(&view), [(id(3), Step::Start)]);
}

#[test]
fn another_one_goes_on_if_the_machine_that_wanted_to_start_is_gone() {
    let mut view = view(3, vec![machine(3, true, vec![])]);
    view.claims = vec![claim(2)];
    assert_eq!(view.step(), Step::Claim(PlaceWhy::Only));
    view.claims.push(claim(3));
    view.mine = Own::Settled;
    assert_eq!(view.step(), Step::Start);
}

#[test]
fn after_a_start_that_failed_the_next_one_waits_and_goes_elsewhere() {
    let mut all = vec![machine(2, true, vec![]), machine(3, true, vec![])];
    all[1].points = 100;
    all[1].has_failed = true;
    let mut view = view(2, all);
    view.claims = vec![claim(3)];
    view.pause = Pause::Lasts;
    let soon = vec![LeadLack::Soon, LeadLack::NoAgent];
    assert_eq!(view.step(), Step::Nobody(soon));
    view.pause = Pause::Over;
    assert_eq!(actors(&view), [(id(2), Step::Claim(PlaceWhy::Best))]);
    // It said nothing for too long.
    view.machines[1].has_failed = false;
    assert_eq!(view.step(), Step::Wait);
    view.claims[0].is_old = true;
    assert_eq!(actors(&view), [(id(3), Step::Claim(PlaceWhy::Best))]);
}

/// murmur was started again in the middle of its own start, and does not know of it.
#[test]
fn a_lost_claim_of_its_own_starts_nothing() {
    let mut view = view(2, vec![machine(2, true, vec![])]);
    view.claims = vec![claim(2)];
    view.pause = Pause::Lasts;
    assert!(matches!(view.step(), Step::Nobody(_)));
}

#[test]
fn a_start_that_runs_already_is_waited_for() {
    let mut view = view(2, vec![machine(2, true, vec![busy("api")])]);
    view.machines[0].is_starting = true;
    assert_eq!(view.step(), Step::Wait);
}

#[test]
fn leads_that_were_started_before_come_first() {
    let warm = Candidate {
        is_warm: true,
        ..agent("helper")
    };
    let all = vec![
        machine(2, true, vec![agent("api")]),
        machine(3, true, vec![warm]),
    ];
    assert_eq!(actors(&view(2, all)), [(id(3), takes("helper"))]);
}

#[test]
fn each_start_waits_longer_and_after_some_the_human_has_to_look() {
    let again = 2 * MINUTE;
    let after = |ages: &[u32]| {
        let ages: Vec<_> = ages.iter().map(|age| *age * MINUTE).collect();
        Pause::after(&ages, again)
    };
    assert_eq!(after(&[]), Pause::Over);
    assert_eq!(after(&[1]), Pause::Lasts);
    assert_eq!(after(&[2]), Pause::Over);
    assert_eq!(after(&[9, 30]), Pause::Lasts);
    assert_eq!(after(&[10, 30]), Pause::Over);
    assert_eq!(after(&[29, 60, 90]), Pause::Lasts);
    let many = [600; MOST_STARTS];
    assert_eq!(after(&many), Pause::TooMany(MOST_STARTS));

    let mut view = view(2, vec![machine(2, true, vec![])]);
    view.pause = after(&many);
    let lacks = vec![LeadLack::TooMany(MOST_STARTS), LeadLack::NoAgent];
    assert_eq!(view.step(), Step::Nobody(lacks));
    // An agent that is there can still lead.
    view.machines[0].agents = vec![agent("api")];
    assert_eq!(view.step(), takes("api"));
}

#[test]
fn if_nobody_can_lead_it_says_what_is_missing() {
    let mut view = view(2, vec![machine(2, false, vec![])]);
    let none = vec![LeadLack::NotAllowed, LeadLack::NoAgent];
    assert_eq!(view.step(), Step::Nobody(none.clone()));
    view.machines[0].may_start = true;
    view.machines[0].unready = Some(Unready::NoPlugin);
    let name = "m2".parse().unwrap();
    let unready = vec![
        LeadLack::Unready(name, Unready::NoPlugin),
        LeadLack::NoAgent,
    ];
    assert_eq!(view.step(), Step::Nobody(unready.clone()));
    view.has_pin = false;
    view.machines[0].agents = vec![busy("api")];
    let all = vec![LeadLack::NoPin, LeadLack::Busy];
    assert_eq!(view.step(), Step::Nobody(all.clone()));
    for lack in none.iter().chain(&unready).chain(&all) {
        assert!(lack.words().split(". ").count() >= 2, "{}", lack.words());
    }
}

/// The router is in no room. It starts once for each absence, and not because an agent is
/// free.
#[test]
fn the_router_keeps_its_own_rules() {
    let all = vec![
        machine(2, true, vec![agent("api")]),
        machine(3, true, vec![]),
    ];
    let mut view = view(2, all);
    view.is_router = true;
    assert_eq!(actors(&view), [(id(2), Step::Claim(PlaceWhy::Best))]);
    view.claims = vec![claim(3)];
    view.machines[1].has_failed = true;
    assert_eq!(view.step(), takes("api"));
}
