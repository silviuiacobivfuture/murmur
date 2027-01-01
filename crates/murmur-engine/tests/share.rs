//! Access of one person to the agents of another one in the same room.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::{office::*, *};
use murmur_core::Policy;
use murmur_engine::{Draft, Engine, EngineError};
use murmur_proto::{
    Attachment, Delivery, Event, GuestAct, Packed, Sender, Share, ShareLevel, ShareRefusal,
    ShareVerdict,
};

const NOW: u64 = 1_000;

fn share(level: ShareLevel) -> Share {
    Share {
        level,
        machines: BTreeSet::from([key(1).id()]),
        until: Some(NOW + 100),
        trusted: BTreeSet::new(),
    }
}

fn stop() -> GuestAct {
    let agent = "one".parse().unwrap();
    GuestAct::Stop { agent }
}

fn bos(engine: &Engine, now: u64) -> Result<ShareVerdict, ShareRefusal> {
    let verdict = engine.guest_verdict(key(2).id(), &stop(), now);
    verdict.map(|(who, verdict)| {
        assert_eq!(who, Some(bo()));
        verdict
    })
}

#[test]
fn access_counts_from_its_start_to_its_end() {
    let (mut a, mut b, _) = office();
    assert_eq!(bos(&a.engine, NOW), Err(ShareRefusal::NoAccess));
    a.engine
        .share(Some(bo()), Some(share(ShareLevel::Full)), NOW)
        .unwrap();
    assert_eq!(bos(&a.engine, NOW), Ok(ShareVerdict::Allowed));
    assert_eq!(bos(&a.engine, NOW + 100), Err(ShareRefusal::Expired));

    talk(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.shares_got(), [(None, share(ShareLevel::Full))]);
    assert!(b.engine.shares_given().is_empty());

    a.engine.share(Some(bo()), None, NOW).unwrap();
    assert_eq!(bos(&a.engine, NOW), Err(ShareRefusal::NoAccess));
    talk(&mut a.engine, &mut b.engine);
    assert!(b.engine.shares_got().is_empty());
}

#[test]
fn a_lower_level_counts_at_once() {
    let (mut a, _, _) = office();
    a.engine
        .share(Some(bo()), Some(share(ShareLevel::Full)), NOW)
        .unwrap();
    a.engine
        .share(Some(bo()), Some(share(ShareLevel::View)), NOW)
        .unwrap();
    assert_eq!(
        bos(&a.engine, NOW),
        Err(ShareRefusal::Level(ShareLevel::Full))
    );
}

#[test]
fn access_to_one_machine_is_none_to_another_of_the_same_person() {
    let (mut a, _, mut c) = office();
    a.engine
        .share(Some(bo()), Some(share(ShareLevel::Full)), NOW)
        .unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(bos(&c.engine, NOW), Err(ShareRefusal::OtherMachine));
}

/// A changed murmur could write that it got something.
#[test]
fn nobody_gives_themselves_access() {
    let (mut a, mut b, _) = office();
    let next = a.engine.versions().seen(key(2).id()) + 1;
    let share = Some(Packed::new(&share(ShareLevel::Full)).unwrap());
    let with = Some(bo());
    let forged = forge(2, next, NOW, &Event::Shared { with, share });
    let taken = a.engine.receive_from(Some(key(2).id()), vec![forged], NOW);
    assert_eq!(taken.unwrap(), 1);
    assert_eq!(bos(&a.engine, NOW), Err(ShareRefusal::NoAccess));
    let own = b
        .engine
        .share(Some(bo()), Some(self::share(ShareLevel::Full)), NOW);
    assert!(matches!(own, Err(EngineError::NoSuchGuest)));
}

#[test]
fn nobody_shares_the_machine_of_somebody_else() {
    let (_, mut b, _) = office();
    let given = b.engine.share(None, Some(share(ShareLevel::Full)), NOW);
    assert!(matches!(given, Err(EngineError::NotYours(_))));
}

#[test]
fn a_guest_who_brings_agents_can_share_them_with_the_owner() {
    let (mut a, mut b, _) = office();
    let mut given = share(ShareLevel::Answer);
    given.machines = BTreeSet::from([key(2).id()]);
    b.engine.share(None, Some(given), NOW).unwrap();
    let look = b.engine.guest_share(key(1).id(), NOW);
    assert_eq!(look.unwrap().0, None);
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.shares_got()[0].0, Some(bo()));
}

#[test]
fn who_is_removed_has_no_access() {
    let (mut a, _, _) = office();
    a.engine
        .share(Some(bo()), Some(share(ShareLevel::Full)), NOW)
        .unwrap();
    a.engine.remove(&"beta".parse().unwrap(), NOW).unwrap();
    assert_eq!(bos(&a.engine, NOW), Err(ShareRefusal::NoAccess));
    let stranger = a.engine.guest_share(key(7).id(), NOW);
    assert_eq!(stranger.unwrap_err(), ShareRefusal::NoAccess);
}

#[test]
fn only_a_looser_policy_asks_the_owner() {
    let (mut a, _, _) = office();
    a.engine
        .share(Some(bo()), Some(share(ShareLevel::Full)), NOW)
        .unwrap();
    let verdict = |policy| {
        let agent = "one".parse().unwrap();
        let act = GuestAct::Policy { agent, policy };
        a.engine.guest_verdict(key(2).id(), &act, NOW).unwrap().1
    };
    assert!(matches!(verdict(Policy::Auto), ShareVerdict::AsksOwner(_)));
    assert!(matches!(verdict(Policy::Inbox), ShareVerdict::AsksOwner(_)));
    assert_eq!(verdict(Policy::Ask), ShareVerdict::Allowed);
    assert_eq!(verdict(Policy::Block), ShareVerdict::Allowed);
}

#[test]
fn access_is_still_known_after_a_restart_of_the_log() {
    let (mut a, _, _) = office();
    a.engine
        .share(Some(bo()), Some(share(ShareLevel::Full)), NOW)
        .unwrap();
    let a = a.restart();
    assert_eq!(bos(&a.engine, NOW), Ok(ShareVerdict::Allowed));
}

fn acts(level: ShareLevel) -> (Machine, Machine) {
    let (mut a, mut b, _) = office();
    a.engine.share(Some(bo()), Some(share(level)), NOW).unwrap();
    talk(&mut a.engine, &mut b.engine);
    (a, b)
}

fn try_it(
    a: &mut Engine,
    act: &GuestAct,
) -> Result<Result<ShareVerdict, ShareRefusal>, EngineError> {
    a.act_for_guest(key(2).id(), act, NOW)
}

fn done(engine: &Engine) -> usize {
    let all = pages(engine, 100).into_iter();
    all.filter(|item| matches!(item.event, Event::Message(_)))
        .count()
}

#[test]
fn a_guest_writes_to_an_agent_of_the_owner_through_the_owners_machine() {
    let (mut a, _) = acts(ShareLevel::Full);
    let write = |agent: &str| GuestAct::Write {
        agent: agent.parse().unwrap(),
        text: "use the new list".into(),
    };
    assert_eq!(
        try_it(&mut a.engine, &write("one")).unwrap(),
        Ok(ShareVerdict::Allowed)
    );
    assert_eq!(done(&a.engine), 1);
    // Both the owner and the agent see whose words these are, also after a restart.
    let written = |engine: &Engine| {
        let all = pages(engine, 100).into_iter();
        let mut all = all.filter(|item| matches!(item.event, Event::Message(_)));
        all.next().unwrap()
    };
    let item = written(&a.engine);
    assert!(
        item.by_guest.is_some() && item.other_human.is_none(),
        "{item:?}"
    );
    // Only what is on this machine has a name here.
    assert!(try_it(&mut a.engine, &write("three")).is_err());
    assert_eq!(done(&a.engine), 1);
}

#[test]
fn who_only_looks_or_answers_writes_nothing() {
    for level in [ShareLevel::View, ShareLevel::Answer] {
        let (mut a, _) = acts(level);
        let write = GuestAct::Write {
            agent: "one".parse().unwrap(),
            text: "x".into(),
        };
        let refused = try_it(&mut a.engine, &write).unwrap();
        assert_eq!(refused, Err(ShareRefusal::Level(ShareLevel::Full)));
        assert_eq!(done(&a.engine), 0);
    }
}

#[test]
fn a_message_that_waits_is_decided_once() {
    let (mut a, mut b) = acts(ShareLevel::Answer);
    let id = send(&mut b.engine, Some("two"), "one@alpha");
    talk(&mut a.engine, &mut b.engine);
    let deny = GuestAct::Decide {
        message: id,
        allow: false,
    };
    assert_eq!(
        try_it(&mut a.engine, &deny).unwrap(),
        Ok(ShareVerdict::Allowed)
    );
    assert_eq!(a.engine.state(id), Some(Delivery::Rejected));
    let again = try_it(&mut a.engine, &deny);
    assert!(matches!(again, Err(EngineError::AlreadyDecided)));
}

#[test]
fn a_question_is_answered_only_while_it_is_open() {
    let (mut a, _) = acts(ShareLevel::Answer);
    let question = a
        .engine
        .ask_human("sa", "Which list?", "", vec![], NOW)
        .unwrap();
    let reply = GuestAct::Reply {
        question,
        text: "The new one".into(),
    };
    assert_eq!(
        try_it(&mut a.engine, &reply).unwrap(),
        Ok(ShareVerdict::Allowed)
    );
    assert!(a.engine.questions().is_empty());
    // Otherwise an answer would be a way to write to the agent.
    assert!(try_it(&mut a.engine, &reply).is_err());
    assert_eq!(done(&a.engine), 1);
}

#[test]
fn what_asks_the_owner_first_does_nothing() {
    let (mut a, _) = acts(ShareLevel::Full);
    let remove = GuestAct::Remove {
        agent: "one".parse().unwrap(),
    };
    let asked = try_it(&mut a.engine, &remove).unwrap();
    assert!(matches!(asked, Ok(ShareVerdict::AsksOwner(_))));
    assert_eq!(a.engine.agents().len(), 1);
}

#[test]
fn a_guest_gets_the_files_of_messages_that_they_see() {
    let (mut a, _) = acts(ShareLevel::View);
    let file = Attachment {
        hash: [8; 32],
        size: 1,
        name: "a.txt".into(),
        media_type: "text/plain".into(),
    };
    let draft = Draft {
        text: "see this".into(),
        attachments: vec![file],
        ..Draft::default()
    };
    let to = "one@alpha".parse().unwrap();
    a.engine.send(Sender::User, &to, draft, NOW).unwrap();
    let bos = key(2).id();
    assert!(a.engine.may_fetch(&[8; 32], bos, NOW));
    assert!(!a.engine.may_fetch(&[9; 32], bos, NOW));
    assert!(!a.engine.may_fetch(&[8; 32], bos, NOW + 100), "it expired");
}

#[test]
fn the_owner_has_a_list_of_what_a_guest_did() {
    let (mut a, _) = acts(ShareLevel::Full);
    let write = GuestAct::Write {
        agent: "one".parse().unwrap(),
        text: "go on".into(),
    };
    try_it(&mut a.engine, &write).unwrap().unwrap();
    try_it(&mut a.engine, &stop()).unwrap().unwrap();
    assert_eq!(a.engine.done_by_guest(Some(bo())).len(), 1, "not done yet");
    a.engine.note_done(key(2).id(), &stop(), NOW).unwrap();
    let a = a.restart();
    let did = a.engine.done_by_guest(Some(bo()));
    let acts: Vec<_> = did.into_iter().map(|(_, _, act)| act.unwrap()).collect();
    assert_eq!(acts, [stop(), write]);
    assert!(a.engine.done_by_guest(None).is_empty());
}
