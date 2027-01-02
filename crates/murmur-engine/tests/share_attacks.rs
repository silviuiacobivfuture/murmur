//! What a guest with a changed murmur, or with a trick, must not get.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::{office::*, *};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    ApprovalOf, Author, Change, Delivery, Event, GuestAct, GuestWish, Packed, PastBy, Share,
    ShareLevel, ShareRefusal, ShareVerdict,
};

const NOW: u64 = 1_000;

fn shared(level: ShareLevel) -> (Machine, Machine) {
    let (mut a, mut b, _) = office();
    let share = Share {
        level,
        machines: BTreeSet::from([key(1).id()]),
        until: None,
        trusted: BTreeSet::new(),
    };
    a.engine.share(Some(bo()), Some(share), NOW).unwrap();
    talk(&mut a.engine, &mut b.engine);
    (a, b)
}

fn act(a: &mut Engine, act: &GuestAct) -> Result<ShareVerdict, ShareRefusal> {
    a.act_for_guest(key(2).id(), act, NOW).unwrap()
}

fn rename(agent: &str, name: &str) -> GuestAct {
    GuestAct::Rename {
        agent: agent.parse().unwrap(),
        name: name.parse().unwrap(),
    }
}

#[test]
fn a_guest_cannot_push_their_acts_out_of_the_list() {
    let (mut a, _) = shared(ShareLevel::Full);
    let write = GuestAct::Write {
        agent: "one".parse().unwrap(),
        text: "go on".into(),
    };
    act(&mut a.engine, &write).unwrap();
    let at = a.engine.done_by_guest(Some(bo()))[0].0;
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let told = |sequence: u64| {
        let act = Packed::new(&rename("one", "nothing")).unwrap();
        let who = Some(bo());
        let event = Event::GuestDid {
            who,
            act,
            entry: None,
        };
        // The first has the very time of the real one, and the others are of the future.
        let millis = at.millis + 1_000 * sequence;
        forge(2, next + sequence, millis, &event)
    };
    let all = (0..600).map(told).collect();
    a.engine.receive_from(Some(key(2).id()), all, NOW).unwrap();
    let acts = |engine: &Engine| -> Vec<_> {
        let did = engine.done_by_guest(Some(bo())).into_iter();
        did.map(|(_, _, act)| act.unwrap()).collect()
    };
    let real = [write];
    assert_eq!(acts(&a.engine), real);
    assert_eq!(acts(&a.restart().engine), real);
}

#[test]
fn who_only_answers_cannot_allow_a_message_of_their_own() {
    for from in [None, Some("two")] {
        let (mut a, mut b) = shared(ShareLevel::Answer);
        let id = send(&mut b.engine, from, "one@alpha");
        talk(&mut a.engine, &mut b.engine);
        let decide = |allow| GuestAct::Decide { message: id, allow };
        let refused = act(&mut a.engine, &decide(true));
        assert_eq!(refused, Err(ShareRefusal::Level(ShareLevel::Full)));
        assert_ne!(a.engine.state(id), Some(Delivery::Ready));
        assert_eq!(
            act(&mut a.engine, &decide(false)),
            Ok(ShareVerdict::Allowed)
        );
    }
    let (mut a, mut b) = shared(ShareLevel::Full);
    let id = send(&mut b.engine, Some("two"), "one@alpha");
    talk(&mut a.engine, &mut b.engine);
    let allow = GuestAct::Decide {
        message: id,
        allow: true,
    };
    assert_eq!(act(&mut a.engine, &allow), Ok(ShareVerdict::Allowed));
}

/// The room asks, though the machine does not.
#[test]
fn a_policy_looser_than_that_of_the_room_asks_the_owner() {
    let (mut a, _) = shared(ShareLevel::Full);
    let machine = murmur_proto::Scope::Machine("alpha".parse().unwrap());
    a.engine
        .set_policy(&machine, Some(Policy::Auto), NOW)
        .unwrap();
    let auto = GuestAct::Policy {
        agent: "one".parse().unwrap(),
        policy: Policy::Auto,
    };
    let verdict = |engine: &Engine| {
        let verdict = engine.guest_verdict(key(2).id(), &auto, NOW);
        verdict.unwrap().1
    };
    assert_eq!(verdict(&a.engine), ShareVerdict::Allowed);
    let change = Change::Approval {
        of: ApprovalOf::Room,
        policy: Some(Policy::Ask),
    };
    enable(&mut a.engine, "other", "other");
    let id = a.engine.ask_change(Author::Human, change, "", NOW).unwrap();
    let asked = a.engine.changes().into_iter().find(|one| one.id == id);
    let seen = asked.unwrap().outcome.unwrap().seen;
    a.engine.answer_change(id, true, &seen, NOW).unwrap();
    assert!(matches!(verdict(&a.engine), ShareVerdict::AsksOwner(_)));
}

#[test]
fn the_history_names_the_guest_and_not_the_owner() {
    let (mut a, _) = shared(ShareLevel::Answer);
    let question = a
        .engine
        .ask_human("sa", "Which list?", "", vec![], NOW)
        .unwrap();
    let reply = GuestAct::Reply {
        question,
        text: "The new one".into(),
    };
    act(&mut a.engine, &reply).unwrap();
    let (lines, _) = a.engine.past(None, None, None, 50).unwrap();
    let line = lines.iter().find(|line| line.what.starts_with("answered"));
    let by = &line.unwrap().by;
    assert!(
        matches!(by, PastBy::Other { name } if name == "bo"),
        "{by:?}"
    );
    let told = a.engine.handover(20_000).unwrap();
    assert!(!told.contains("The Human wrote"), "{told}");
}

/// The owner says yes to one agent. Its name must not lead to another one.
#[test]
fn a_yes_never_reaches_an_agent_that_got_the_name_later() {
    let (mut a, _) = shared(ShareLevel::Full);
    enable(&mut a.engine, "prod", "prod");
    let remove = GuestAct::Remove {
        agent: "one".parse().unwrap(),
    };
    assert!(matches!(
        act(&mut a.engine, &remove),
        Ok(ShareVerdict::AsksOwner(_))
    ));
    a.engine.ask_for_guest(key(2).id(), &remove, NOW).unwrap();
    assert_eq!(a.engine.changes().len(), 1);
    act(&mut a.engine, &rename("one", "x")).unwrap();
    act(&mut a.engine, &rename("prod", "one")).unwrap();
    assert!(a.engine.changes().is_empty(), "{:?}", a.engine.changes());
    // Also if the yes came from another machine, which cannot know it.
    let one = "one".parse().unwrap();
    let granted = a
        .engine
        .grant_guest((&one, "sa"), Some(bo()), GuestWish::Remove, NOW);
    assert!(matches!(granted, Err(EngineError::RequestEnded)));
    assert_eq!(a.engine.agents().len(), 2);
}

#[test]
fn a_guest_learns_no_folder_from_a_name_that_is_taken() {
    let (mut a, _) = shared(ShareLevel::Full);
    enable(&mut a.engine, "other", "other");
    let taken = a
        .engine
        .act_for_guest(key(2).id(), &rename("one", "other"), NOW);
    let said = taken.unwrap_err().to_string();
    assert!(
        said.contains("already") && !said.contains("secret"),
        "{said}"
    );
}
