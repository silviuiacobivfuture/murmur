//! Access of one person to the agents of another one in the same room.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::{office::*, *};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Event, GuestAct, Packed, Share, ShareLevel, ShareRefusal, ShareVerdict};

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
    let mut verdict = |policy| {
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
