#![allow(clippy::unwrap_used)]

use super::*;

fn id(seed: u8) -> MachineId {
    MachineId([seed; 32])
}

fn agent(name: &str) -> Candidate {
    Candidate {
        agent: name.parse().unwrap(),
        is_warm: false,
        is_busy: false,
        has_tasks: false,
    }
}

fn machine(seed: u8, may_start: bool, agents: Vec<Candidate>) -> Machine {
    Machine {
        id: id(seed),
        name: format!("m{seed}").parse().unwrap(),
        may_start,
        is_starting: false,
        has_failed: false,
        agents,
    }
}

fn view(own: u8, machines: Vec<Machine>) -> View {
    View {
        own: id(own),
        has_pin: true,
        recent: 0,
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

/// However the machines look at it, exactly one of them acts.
fn actors(view: &View) -> Vec<Step> {
    let all = view.machines.iter().map(|one| {
        let view = View {
            own: one.id,
            ..view.clone()
        };
        view.step()
    });
    all.filter(|step| *step != Step::Wait).collect()
}

#[test]
fn exactly_one_machine_says_that_it_starts_a_lead() {
    let all = vec![
        machine(1, false, vec![agent("api")]),
        machine(2, true, vec![]),
        machine(3, true, vec![agent("web")]),
    ];
    assert_eq!(actors(&view(1, all)), [Step::Claim]);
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

/// One change of the lead during another one.
#[test]
fn another_one_goes_on_if_the_machine_that_wanted_to_start_is_gone() {
    let mut view = view(3, vec![machine(3, true, vec![])]);
    view.claims = vec![claim(2)];
    assert_eq!(view.step(), Step::Claim);
    view.claims.push(claim(3));
    view.mine = Own::Settled;
    assert_eq!(view.step(), Step::Start);
}

/// To start one costs money, so nobody tries twice.
#[test]
fn after_a_start_that_failed_an_agent_leads_and_no_second_one_starts() {
    let others = vec![agent("api")];
    let all = vec![machine(2, true, others), machine(3, true, vec![])];
    let mut view = view(2, all);
    view.claims = vec![claim(3)];
    view.machines[1].has_failed = true;
    assert_eq!(view.step(), takes("api"));
    // It said nothing for too long.
    view.machines[1].has_failed = false;
    assert_eq!(view.step(), Step::Wait);
    view.claims[0].is_old = true;
    assert_eq!(view.step(), takes("api"));
    // murmur was started again in the middle of its own start, and does not know of it.
    view.claims = vec![claim(2)];
    view.mine = Own::None;
    assert_eq!(view.step(), takes("api"));
    view.machines[0].agents.clear();
    let failed = LeadLack::StartFailed("m2".parse().unwrap());
    assert_eq!(view.step(), Step::Nobody(vec![failed, LeadLack::NoAgent]));
}

#[test]
fn a_start_that_runs_already_is_waited_for() {
    let mut view = view(2, vec![machine(2, true, vec![agent("api")])]);
    view.machines[0].is_starting = true;
    assert_eq!(view.step(), Step::Wait);
}

#[test]
fn without_a_pin_or_a_permission_a_free_agent_leads() {
    let busy = Candidate {
        is_busy: true,
        ..agent("aaa")
    };
    let given = Candidate {
        has_tasks: true,
        ..agent("bbb")
    };
    let all = vec![
        machine(2, false, vec![busy, given]),
        machine(3, false, vec![agent("web"), agent("zoo")]),
    ];
    assert_eq!(actors(&view(2, all.clone())), [takes("web")]);
    let mut view = view(2, all);
    view.machines[0].may_start = true;
    view.has_pin = false;
    assert_eq!(actors(&view), [takes("web")]);
}

#[test]
fn leads_that_were_started_before_come_first_since_they_cost_nothing() {
    let warm = Candidate {
        is_warm: true,
        ..agent("helper")
    };
    let all = vec![
        machine(2, true, vec![agent("api")]),
        machine(3, true, vec![warm]),
    ];
    assert_eq!(actors(&view(2, all)), [takes("helper")]);
}

#[test]
fn a_lead_that_stops_again_and_again_is_not_replaced_without_end() {
    let mut view = view(2, vec![machine(2, true, vec![])]);
    view.recent = MOST_STARTS;
    let many = LeadLack::TooMany(MOST_STARTS);
    assert_eq!(view.step(), Step::Nobody(vec![many, LeadLack::NoAgent]));
    view.machines[0].agents = vec![agent("api")];
    assert_eq!(view.step(), takes("api"));
}

#[test]
fn if_nobody_can_lead_it_says_what_is_missing() {
    let mut view = view(2, vec![machine(2, false, vec![])]);
    let all = vec![LeadLack::NotAllowed, LeadLack::NoAgent];
    assert_eq!(view.step(), Step::Nobody(all));
    view.has_pin = false;
    view.machines[0].agents = vec![Candidate {
        is_busy: true,
        ..agent("api")
    }];
    let all = vec![LeadLack::NoPin, LeadLack::Busy];
    assert_eq!(view.step(), Step::Nobody(all.clone()));
    for lack in all {
        assert!(lack.words().split(". ").count() >= 2, "{}", lack.words());
    }
}
