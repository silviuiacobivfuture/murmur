//! Asking another person for an agent, and that nobody gets more by it than its owner gave.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{collections::BTreeSet, path::Path};

use common::{office::*, *};
use murmur_core::{Address, Label};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRef, EntryId, Event, GuestAct, HumanId, LendAnswer, Loan, OPEN_WISHES, Packed, PersonBond,
    SetAsk, ShareLevel, ShareRefusal, ShareVerdict, Tune, TuneOf, WISH_MILLIS, WISHES_A_DAY,
    WishInfo, WishState,
};

const NOW: u64 = 1_000;
const DAY: u64 = 24 * 60 * 60 * 1000;

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

/// alpha and gamma belong to ann, beta to bo. Two agents run on alpha.
fn named() -> (Machine, Machine, Machine) {
    let (mut a, mut b, mut c) = office();
    a.engine.name_human(None, name("ann"), NOW).unwrap();
    for (claude, agent) in [("s-api", "api"), ("s-web", "web")] {
        let folder = Path::new("/home/x").join(agent);
        let named = Some(name(agent));
        a.engine
            .enable_agent(claude, named, None, &folder, NOW)
            .unwrap();
    }
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    (a, b, c)
}

fn ask(b: &mut Engine, now: u64) -> EntryId {
    let why = "to check my plan";
    b.ask_for_agent(&name("ann"), why, None, now).unwrap()
}

/// On alpha, where ann has api and web.
fn address(agent: &str) -> Address {
    format!("{agent}@alpha").parse().unwrap()
}

fn lend(a: &mut Engine, wish: EntryId, agent: &str, level: ShareLevel, until: Option<u64>) {
    let agent = address(agent);
    a.lend(wish, &agent, (level, until), BTreeSet::new(), NOW)
        .unwrap();
}

fn stop(agent: &str) -> GuestAct {
    GuestAct::Stop { agent: name(agent) }
}

/// What alpha says to beta.
fn may(a: &Engine, act: &GuestAct, now: u64) -> Result<ShareVerdict, ShareRefusal> {
    let verdict = a.guest_verdict(key(2).id(), act, now);
    verdict.map(|(_, verdict)| verdict)
}

fn only(engine: &Engine, now: u64) -> WishInfo {
    let mut all = engine.wish_list(now);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
}

/// What a changed murmur of `seed` tells to `engine`.
fn says(engine: &mut Engine, seed: u8, to: Option<HumanId>, bond: &PersonBond) {
    let bond = Packed::new(bond).unwrap();
    let next = engine.versions().seen(key(seed).id()) + 1;
    let forged = forge(seed, next, NOW, &Event::Bond { to, bond });
    assert_eq!(engine.receive(vec![forged], NOW).unwrap(), 1);
}

fn yes_for(wish: EntryId, seen: [u8; 32], level: ShareLevel) -> PersonBond {
    PersonBond::Answered {
        wish,
        seen,
        answer: LendAnswer::Lent(Loan {
            agent: AgentRef {
                machine: key(1).id(),
                agent: name("api"),
            },
            level,
            until: None,
            trusted: BTreeSet::new(),
        }),
    }
}

#[test]
fn a_lent_agent_can_be_used_and_no_other_one() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    let waiting = a.engine.wishes_waiting(NOW);
    assert_eq!(waiting[0].why, "to check my plan");
    assert!(may(&a.engine, &stop("api"), NOW).is_err());

    lend(&mut a.engine, wish, "api", ShareLevel::Full, None);
    assert_eq!(may(&a.engine, &stop("api"), NOW), Ok(ShareVerdict::Allowed));
    assert!(may(&a.engine, &stop("web"), NOW).is_err());
    let view = a
        .engine
        .guest_view(key(2).id(), None, NOW)
        .unwrap()
        .unwrap();
    let names: Vec<_> = view
        .agents
        .iter()
        .map(|agent| agent.name.as_str())
        .collect();
    assert_eq!(names, ["api"]);

    talk(&mut a.engine, &mut b.engine);
    let got = only(&b.engine, NOW);
    assert!(got.is_yours && got.state == WishState::Lent);
    assert_eq!(b.engine.loans_got(NOW).len(), 1);
    assert!(a.engine.wishes_waiting(NOW).is_empty());
}

#[test]
fn full_control_of_a_lent_agent_has_its_commands_but_not_those_from_before() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    let may_drive = |a: &Engine, agent| a.guest_may_drive(key(2).id(), &name(agent), NOW + 5);
    assert!(may_drive(&a.engine, "api").is_err());

    lend(&mut a.engine, wish, "api", ShareLevel::Full, None);
    assert_eq!(may_drive(&a.engine, "api"), Ok(NOW));
    assert!(may_drive(&a.engine, "web").is_err());
    let set = |agent| GuestAct::Set {
        agent: name(agent),
        set: SetAsk {
            of: TuneOf::Agent,
            tune: Tune::default(),
            sure: false,
        },
    };
    assert_eq!(may(&a.engine, &set("api"), NOW), Ok(ShareVerdict::Allowed));
    assert!(may(&a.engine, &set("web"), NOW).is_err());
}

#[test]
fn a_lower_level_allows_no_more_than_it_says() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    lend(&mut a.engine, wish, "api", ShareLevel::View, None);
    let refused = may(&a.engine, &stop("api"), NOW);
    assert_eq!(refused, Err(ShareRefusal::Level(ShareLevel::Full)));
    let refused = a.engine.guest_may_drive(key(2).id(), &name("api"), NOW);
    assert!(refused.is_err());
}

#[test]
fn either_side_ends_it_and_an_old_yes_does_not_bring_it_back() {
    for ends_guest in [true, false] {
        let (mut a, mut b, _) = named();
        let wish = ask(&mut b.engine, NOW);
        talk(&mut a.engine, &mut b.engine);
        let seen = a.engine.mark(wish).unwrap();
        lend(&mut a.engine, wish, "api", ShareLevel::Full, None);
        talk(&mut a.engine, &mut b.engine);
        let who = if ends_guest { &mut b } else { &mut a };
        who.engine.end_agent_wish(wish, NOW).unwrap();
        talk(&mut a.engine, &mut b.engine);
        assert!(may(&a.engine, &stop("api"), NOW).is_err());
        assert_eq!(only(&a.engine, NOW).ended_by_you, !ends_guest);
        // The same yes once more, by another machine of the owner.
        says(
            &mut a.engine,
            3,
            Some(bo()),
            &yes_for(wish, seen, ShareLevel::Full),
        );
        assert!(may(&a.engine, &stop("api"), NOW).is_err());
        assert_eq!(only(&a.engine, NOW).state, WishState::Ended);
    }
}

#[test]
fn it_ends_by_the_clock_of_the_owner() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    lend(&mut a.engine, wish, "api", ShareLevel::Full, Some(NOW + 10));
    assert!(may(&a.engine, &stop("api"), NOW + 9).is_ok());
    assert!(may(&a.engine, &stop("api"), NOW + 10).is_err());
    assert_eq!(only(&a.engine, NOW + 10).state, WishState::Over);
}

#[test]
fn nobody_answers_their_own_wish_or_one_that_was_not_made() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    let seen = b.engine.mark(wish).unwrap();
    let full = (ShareLevel::Full, None);
    let refused = b
        .engine
        .lend(wish, &address("api"), full, BTreeSet::new(), NOW);
    assert_eq!(refused, Err(EngineError::WishOver));
    talk(&mut a.engine, &mut b.engine);
    // bo says yes in the place of ann, to all who could count.
    for to in [None, Some(bo())] {
        says(&mut a.engine, 2, to, &yes_for(wish, seen, ShareLevel::Full));
    }
    assert!(may(&a.engine, &stop("api"), NOW).is_err());
    assert_eq!(only(&a.engine, NOW).state, WishState::Waits);

    // ann says yes to what nobody asked for.
    let never = EntryId {
        author: key(2).id(),
        sequence: 9_999,
    };
    says(
        &mut a.engine,
        3,
        Some(bo()),
        &yes_for(never, seen, ShareLevel::Full),
    );
    assert!(may(&a.engine, &stop("api"), NOW).is_err());
}

#[test]
fn a_yes_counts_only_for_the_words_that_were_shown() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    says(
        &mut a.engine,
        3,
        Some(bo()),
        &yes_for(wish, [9; 32], ShareLevel::Full),
    );
    assert!(may(&a.engine, &stop("api"), NOW).is_err());
}

#[test]
fn two_machines_that_say_yes_at_once_lend_one_agent() {
    let (mut a, mut b, mut c) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    lend(&mut a.engine, wish, "api", ShareLevel::View, None);
    let web = address("web");
    c.engine
        .lend(wish, &web, (ShareLevel::Full, None), BTreeSet::new(), NOW)
        .unwrap();
    talk(&mut a.engine, &mut c.engine);
    talk(&mut a.engine, &mut b.engine);
    let all = [&a.engine, &b.engine, &c.engine].map(|engine| {
        let info = only(engine, NOW);
        (info.agent, info.level)
    });
    assert_eq!(all[0], all[1]);
    assert_eq!(all[0], all[2]);
    let view = a
        .engine
        .guest_view(key(2).id(), None, NOW)
        .unwrap()
        .unwrap();
    assert_eq!(view.agents.len(), 1);
}

#[test]
fn a_no_wins_over_a_yes_of_another_machine() {
    let (mut a, mut b, mut c) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    lend(&mut a.engine, wish, "api", ShareLevel::Full, None);
    c.engine.refuse_wish(wish, "not this week", NOW).unwrap();
    talk(&mut a.engine, &mut c.engine);
    talk(&mut a.engine, &mut b.engine);
    assert!(may(&a.engine, &stop("api"), NOW).is_err());
    let got = only(&b.engine, NOW);
    assert_eq!(
        (got.state, got.answer.as_str()),
        (WishState::Refused, "not this week")
    );
}

#[test]
fn nobody_lends_what_is_not_theirs() {
    let (mut a, mut b, _) = named();
    let to = b.engine.human_name(Some(bo())).unwrap();
    let wish = a.engine.ask_for_agent(&to, "a second look", None, NOW);
    let wish = wish.unwrap();
    talk(&mut a.engine, &mut b.engine);
    let api = address("api");
    let full = (ShareLevel::Full, None);
    assert!(
        b.engine
            .lend(wish, &api, full, BTreeSet::new(), NOW)
            .is_err()
    );
}

#[test]
fn who_is_removed_or_blocked_has_no_agent_any_more() {
    for is_block in [true, false] {
        let (mut a, mut b, _) = named();
        let wish = ask(&mut b.engine, NOW);
        talk(&mut a.engine, &mut b.engine);
        lend(&mut a.engine, wish, "api", ShareLevel::Full, None);
        if is_block {
            let who = a.engine.human_name(Some(bo())).unwrap();
            a.engine.block_person(&who, true, NOW).unwrap();
            // What came back with the yes to them again is over all the same.
            a.engine.block_person(&who, false, NOW).unwrap();
        } else {
            a.engine.remove(&name("beta"), NOW).unwrap();
        }
        assert!(may(&a.engine, &stop("api"), NOW).is_err());
    }
}

#[test]
fn another_claude_that_gets_the_name_is_not_lent() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    lend(&mut a.engine, wish, "api", ShareLevel::Full, None);
    a.engine.disable_agent("s-api", NOW).unwrap();
    let named = Some(name("api"));
    let folder = Path::new("/home/x/secret");
    a.engine
        .enable_agent("s-new", named, None, folder, NOW)
        .unwrap();
    assert!(may(&a.engine, &stop("api"), NOW).is_err());
}

#[test]
fn wishes_in_masses_stop_at_the_sender_and_at_the_receiver() {
    let (mut a, mut b, _) = named();
    for _ in 0..OPEN_WISHES {
        ask(&mut b.engine, NOW);
    }
    let more = b.engine.ask_for_agent(&name("ann"), "more", None, NOW);
    assert!(matches!(more, Err(EngineError::TooManyWishes(_))));
    talk(&mut a.engine, &mut b.engine);
    // A changed murmur does not stop.
    for _ in 0..50 {
        let asked = PersonBond::AgentAsked {
            why: "again".into(),
            millis: None,
        };
        says(&mut a.engine, 2, None, &asked);
    }
    assert_eq!(a.engine.wishes_waiting(NOW).len(), OPEN_WISHES);
    let first = a.engine.wishes_waiting(NOW);
    for wish in first {
        a.engine.refuse_wish(wish.id, "", NOW).unwrap();
    }
    // Of the same day no more than that come after them.
    let mut answered = OPEN_WISHES;
    while let Some(wish) = a.engine.wishes_waiting(NOW).first() {
        answered += 1;
        let id = wish.id;
        a.engine.refuse_wish(id, "", NOW).unwrap();
        assert!(answered <= WISHES_A_DAY);
    }
}

#[test]
fn a_wish_needs_a_reason_and_ends_after_a_week() {
    let (mut a, mut b, _) = named();
    for why in ["", "  ", &"x".repeat(501)] {
        let refused = b.engine.ask_for_agent(&name("ann"), why, None, NOW);
        assert!(matches!(refused, Err(EngineError::WishReason)));
    }
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    let late = NOW + WISH_MILLIS + DAY;
    assert!(a.engine.wishes_waiting(late).is_empty());
    assert_eq!(only(&b.engine, late).state, WishState::Expired);
    let full = (ShareLevel::Full, None);
    let api = address("api");
    let refused = a.engine.lend(wish, &api, full, BTreeSet::new(), late);
    assert!(matches!(refused, Err(EngineError::WishOver)));
}

#[test]
fn it_is_the_same_after_a_restart() {
    let (mut a, mut b, _) = named();
    let wish = ask(&mut b.engine, NOW);
    talk(&mut a.engine, &mut b.engine);
    lend(&mut a.engine, wish, "api", ShareLevel::Full, None);
    let before = a.engine.wish_list(NOW);
    let a = a.restart();
    assert_eq!(a.engine.wish_list(NOW), before);
    assert!(may(&a.engine, &stop("api"), NOW).is_ok());
}
