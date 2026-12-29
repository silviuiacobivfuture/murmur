//! The rule for approvals between members of a team, and the Human's yes to it.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, teams::*, *};
use murmur_core::{Diagnostic, Policy::*};
use murmur_engine::Engine;
use murmur_proto::{AgentInfo, Author, Delivery, MAX_OPEN_CHANGES, MAX_ROOM_CHANGES, NamedChange};

const DAY: u64 = 24 * 60 * 60 * 1000;

fn enable_at(engine: &mut Engine, session: &str, name: &str) {
    enable(engine, session, name);
}

/// Tells each machine which agents the other has, as the daemons do.
fn meet(a: &mut Engine, b: &mut Engine) {
    sync(a, b);
    let (of_a, of_b): (Vec<AgentInfo>, Vec<AgentInfo>) = (a.agents(), b.agents());
    a.set_remote_policy(b.id(), Some(b.machine_policy()));
    b.set_remote_policy(a.id(), Some(a.machine_policy()));
    a.set_remote_agents(b.id(), of_b);
    b.set_remote_agents(a.id(), of_a);
}

/// `lead` on alpha, `api` and `web` in @shop, and `review` outside of it.
fn shop() -> (Machine, Machine) {
    let (mut a, mut b) = pair();
    enable_at(&mut a.engine, "api", "api");
    enable_at(&mut b.engine, "web", "web");
    enable_at(&mut b.engine, "review", "review");
    meet(&mut a.engine, &mut b.engine);
    for one in ["api@alpha", "web@beta"] {
        let (team, one) = ("shop".parse().unwrap(), one.parse().unwrap());
        a.engine.set_team(team, one, true, 1_000).unwrap();
    }
    meet(&mut a.engine, &mut b.engine);
    (a, b)
}

/// The examples of the guide.
#[test]
fn the_first_line_that_is_set_counts() {
    let (mut a, mut b) = shop();
    assert_eq!(why(&a.engine, "web@beta", "api@alpha"), "ask default");
    yes(&mut a.engine, team("shop", Some(Auto)));
    yes(&mut a.engine, member_of("shop", "web@beta", Some(Ask)));
    yes(&mut a.engine, agent("review@beta", Some(Inbox)));
    yes(&mut a.engine, on("beta", Some(Ask)));
    meet(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        for (from, to, expected) in [
            ("web@beta", "api@alpha", "auto team shop"),
            ("api@alpha", "web@beta", "ask member of shop"),
            ("review@beta", "api@alpha", "ask default"),
            ("api@alpha", "review@beta", "inbox agent"),
            // The lead counts as a member of every team.
            ("one@alpha", "api@alpha", "auto team shop"),
            ("one@alpha", "web@beta", "ask member of shop"),
            ("api@alpha", "one@alpha", "auto team shop"),
            ("api@alpha", "two@beta", "ask machine"),
        ] {
            assert_eq!(why(engine, from, to), expected, "{from} {to}");
        }
    }
    // A second team that is stricter wins in the same line.
    let audit = || "audit".parse().unwrap();
    for one in ["api@alpha", "web@beta"] {
        let one = one.parse().unwrap();
        a.engine.set_team(audit(), one, true, 1_000).unwrap();
    }
    yes(&mut a.engine, team("audit", Some(Ask)));
    assert_eq!(why(&a.engine, "web@beta", "api@alpha"), "ask team audit");
    yes(&mut a.engine, member_of("shop", "api@alpha", Some(Auto)));
    assert_eq!(
        why(&a.engine, "web@beta", "api@alpha"),
        "auto member of shop"
    );
}

#[test]
fn messages_follow_the_rule_and_the_yes_of_another_machine() {
    let (mut a, mut b) = shop();
    let before = send(&mut b.engine, Some("web"), "api@alpha");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(before), Some(Delivery::AwaitingApproval));

    let id = ask(
        &mut a.engine,
        Author::Agent("api".parse().unwrap()),
        team("shop", Some(Auto)),
    );
    let id = id.unwrap();
    meet(&mut a.engine, &mut b.engine);
    let asked = send(&mut b.engine, Some("web"), "api@alpha");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(asked), Some(Delivery::AwaitingApproval));

    let shown = &b.engine.changes()[0];
    assert_eq!((shown.id, shown.why.as_str()), (id, "because"));
    let outcome = shown.outcome.clone().unwrap();
    assert!(outcome.loosens && outcome.guarded);
    let flows = outcome
        .flows
        .iter()
        .map(|flow| (flow.to.to_string(), flow.after));
    let mut flows: Vec<_> = flows.collect();
    flows.sort_by(|a, b| a.0.cmp(&b.0));
    let auto = |to: &str| (to.to_owned(), Auto);
    assert_eq!(
        flows,
        [auto("api@alpha"), auto("one@alpha"), auto("web@beta")]
    );
    b.engine
        .answer_change(id, true, &outcome.seen, 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    let after = send(&mut b.engine, Some("web"), "api@alpha");
    let outside = send(&mut b.engine, Some("review"), "api@alpha");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(after), Some(Delivery::Ready));
    assert_eq!(a.engine.state(outside), Some(Delivery::AwaitingApproval));
    // What waited already goes on waiting.
    assert_eq!(a.engine.state(asked), Some(Delivery::AwaitingApproval));
    let a = a.restart();
    assert_eq!(why(&a.engine, "web@beta", "api@alpha"), "auto team shop");
    assert!(a.engine.changes().is_empty());
}

#[test]
fn a_yes_counts_only_for_the_outcome_that_was_shown() {
    let (mut a, _b) = shop();
    let id = ask(&mut a.engine, Author::Somebody, team("shop", Some(Auto))).unwrap();
    let seen = a.engine.changes()[0].outcome.clone().unwrap().seen;
    // Whoever asked makes the team larger while the Human reads.
    let two = "two@beta".parse().unwrap();
    a.engine
        .set_team("shop".parse().unwrap(), two, true, 1_000)
        .unwrap();
    for seen in [seen.as_str(), ""] {
        let refused = a.engine.answer_change(id, true, seen, 1_000).unwrap_err();
        assert_eq!(refused.code(), "change.outdated");
    }
    assert_eq!(why(&a.engine, "web@beta", "api@alpha"), "ask default");
    accept(&mut a.engine, id).unwrap();
    assert_eq!(why(&a.engine, "two@beta", "api@alpha"), "auto team shop");
    let again = a.engine.answer_change(id, true, "", 1_000).unwrap_err();
    assert_eq!(again.code(), "change.answered");
}

#[test]
fn a_no_changes_nothing_and_counts_for_a_day() {
    let (mut a, _b) = shop();
    let api = || Author::Agent("api".parse().unwrap());
    let change = || team("shop", Some(Auto));
    let id = ask(&mut a.engine, api(), change()).unwrap();
    // The same wish is not a second request, whoever has it.
    assert_eq!(ask(&mut a.engine, Author::Somebody, change()).unwrap(), id);
    a.engine.answer_change(id, false, "", 1_000).unwrap();
    assert_eq!(why(&a.engine, "web@beta", "api@alpha"), "ask default");
    let refused = ask(&mut a.engine, Author::Somebody, change()).unwrap_err();
    assert_eq!(refused.code(), "change.refused");
    let meant = a.engine.meant(change()).unwrap();
    assert!(a.engine.ask_change(api(), meant, "", 1_001 + DAY).is_ok());
    // The Human may change their mind at any time.
    yes(&mut a.engine, change());
}

#[test]
fn nobody_can_flood_the_human() {
    let (mut a, mut b) = shop();
    let api = Author::Agent("api".parse().unwrap());
    let mut asked = 0;
    let mut last = String::new();
    for policy in [Auto, Inbox, Block] {
        for change in [team("shop", Some(policy)), on("beta", Some(policy))] {
            match ask(&mut a.engine, api.clone(), change) {
                Ok(_) => asked += 1,
                Err(error) => last = error.code().into(),
            }
        }
    }
    assert_eq!(
        (asked, last.as_str()),
        (MAX_OPEN_CHANGES, "change.too_many")
    );
    for number in 0..MAX_ROOM_CHANGES {
        let name = format!("room-{number}").parse().unwrap();
        let change = murmur_proto::Change::RenameRoom { name };
        let _ = ask(&mut a.engine, Author::Somebody, change);
    }
    assert_eq!(a.engine.changes().len(), MAX_ROOM_CHANGES);
    sync(&mut a.engine, &mut b.engine);
    // It does not keep the Human from deciding themselves.
    yes(&mut b.engine, team("shop", Some(Block)));
    let gone = ask(
        &mut a.engine,
        Author::Agent("nobody".parse().unwrap()),
        team("shop", None),
    );
    assert_eq!(gone.unwrap_err().code(), "agent.not_enabled");
}

#[test]
fn what_changes_nothing_is_no_request() {
    let (mut a, _b) = shop();
    for change in [
        team("shop", None),
        on("alpha", None),
        agent("api@alpha", None),
        member_of("shop", "api@alpha", None),
        join("shop", "api@alpha", true),
        join("shop", "two@beta", false),
        murmur_proto::Change::Lead {
            agent: "one@alpha".parse().unwrap(),
        },
    ] {
        let refused = ask(&mut a.engine, Author::Human, change).unwrap_err();
        assert_eq!(refused.code(), "change.nothing");
    }
}

/// A setting that is stricter, and a return to being asked, let nothing pass.
#[test]
fn only_what_passes_without_the_human_is_looser() {
    let (mut a, _b) = shop();
    for (change, loosens) in [
        (on("alpha", Some(Auto)), true),
        (on("alpha", Some(Inbox)), true),
        (on("alpha", Some(Ask)), false),
        (on("alpha", Some(Block)), false),
        (team("shop", Some(Block)), false),
        (team("shop", Some(Inbox)), true),
        (member_of("shop", "web@beta", Some(Auto)), true),
        (member_of("shop", "web@beta", Some(Block)), false),
    ] {
        assert_eq!(
            outcome(&a.engine, change.clone()).loosens,
            loosens,
            "{change:?}"
        );
    }
    yes(&mut a.engine, on("alpha", Some(Block)));
    assert!(!outcome(&a.engine, on("alpha", Some(Ask))).loosens);
    yes(&mut a.engine, on("alpha", Some(Auto)));
    assert!(!outcome(&a.engine, on("alpha", Some(Inbox))).loosens);
    yes(&mut a.engine, team("shop", Some(Ask)));
    // Without the team, what is set for the machine counts again.
    assert!(outcome(&a.engine, team("shop", None)).loosens);
    assert!(outcome(&a.engine, end("shop")).loosens);
    assert!(outcome(&a.engine, join("shop", "api@alpha", false)).loosens);
}

/// What it would do on a machine that is away is not known, so it counts as looser.
#[test]
fn a_machine_that_is_away_is_not_guessed_about() {
    let (mut a, mut b) = shop();
    yes(&mut a.engine, team("shop", Some(Block)));
    sync(&mut a.engine, &mut b.engine);
    let a = a.restart();
    let outcome = outcome(&a.engine, team("shop", None));
    assert!(outcome.loosens);
    assert!(
        outcome.notes[0].starts_with("beta is away"),
        "{:?}",
        outcome.notes
    );
}

#[test]
fn a_guest_gains_nothing_and_decides_only_for_themselves() {
    let (mut a, mut b, _c) = office();
    let crew = || "crew".parse().unwrap();
    for one in ["one@alpha", "two@beta", "three@gamma"] {
        a.engine
            .set_team(crew(), one.parse().unwrap(), true, 1_000)
            .unwrap();
    }
    yes(&mut a.engine, team("crew", Some(Auto)));
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(why(&a.engine, "three@gamma", "one@alpha"), "auto team crew");
    for engine in [&a.engine, &b.engine] {
        assert_eq!(why(engine, "two@beta", "one@alpha"), "ask default");
        assert_eq!(why(engine, "one@alpha", "two@beta"), "ask default");
    }
    // Nor do they learn of it.
    let seen = b.engine.team_settings(&crew()).unwrap();
    assert_eq!((seen.approval, seen.members.len()), (None, 3));
    for (change, code) in [
        (team("crew", Some(Auto)), "room.not_owner"),
        (
            member_of("crew", "one@alpha", Some(Auto)),
            "human.not_yours",
        ),
        (on("alpha", Some(Auto)), "human.not_yours"),
        (join("crew", "three@gamma", false), "human.not_yours"),
        (end("crew"), "room.not_owner"),
    ] {
        let refused = ask(&mut b.engine, Author::Human, change).unwrap_err();
        assert_eq!(refused.code(), code);
    }
    yes(&mut b.engine, on("beta", Some(Auto)));
    let id = ask(&mut b.engine, Author::Somebody, on("beta", Some(Block))).unwrap();
    talk(&mut a.engine, &mut b.engine);
    assert!(a.engine.changes().is_empty());
    let refused = a.engine.answer_change(id, true, "", 1_000).unwrap_err();
    assert_eq!(refused.code(), "change.unknown");
}

/// Every combination of the four settings, for a sender in the team and for one that
/// is not in it.
#[test]
fn the_rule_holds_for_every_combination() {
    let (mut a, _b) = shop();

    let all = [None, Some(Block), Some(Ask), Some(Inbox), Some(Auto)];
    let mut set = |change: NamedChange| {
        let meant = a.engine.meant(change.clone()).unwrap();
        match a.engine.ask_change(Author::Human, meant, "", 1_000) {
            Ok(id) => accept(&mut a.engine, id).unwrap(),
            Err(error) => assert_eq!(error.code(), "change.nothing", "{change:?}"),
        }
        let says = |from: &str| {
            let verdict = a
                .engine
                .why(&from.parse().unwrap(), &"api@alpha".parse().unwrap());
            verdict.unwrap().policy
        };
        (says("web@beta"), says("one@alpha"), says("two@beta"))
    };
    for machine in all {
        set(on("alpha", machine));
        for team_says in all {
            set(team("shop", team_says));
            for own in all {
                set(agent("api@alpha", own));
                for member in all {
                    let found = set(member_of("shop", "api@alpha", member));
                    let outside = own.or(machine).unwrap_or(Ask);
                    let inside = member.or(own).or(team_says).or(machine).unwrap_or(Ask);
                    let case = (member, own, team_says, machine);
                    assert_eq!(found, (inside, inside, outside), "{case:?}");
                }
            }
        }
    }
}
