//! Waiting for the lead, and what versions before 0.9 wrote about the one machine that
//! served the page: it stays readable.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::*, office::*, roles::*, *};
use murmur_engine::EngineError;
use murmur_proto::{Event, Role, RoleEnd};

const FAR: u64 = 4_000_000_000_000;

fn ask(holder: u8, to: u8) -> Event {
    Event::RoleAsked {
        role: Role::Main,
        holder: id(holder),
        to: id(to),
    }
}

#[test]
fn the_latest_old_choice_is_read_and_survives_a_restart() {
    let (mut a, _, mut c) = trio();
    assert_eq!(a.engine.old_page(), None);
    claim(&mut a.engine, 2, 1_000, &old_main(1, true));
    claim(&mut a.engine, 3, 2_000, &old_main(3, false));
    claim(&mut a.engine, 2, 1_500, &old_main(2, true));
    sync(&mut a.engine, &mut c.engine);
    let c = c.restart();
    for engine in [&a.engine, &c.engine] {
        assert_eq!(engine.old_page(), Some((false, id(3))));
    }
}

#[test]
fn an_old_choice_from_the_end_of_time_does_not_count() {
    let (mut a, _) = pair();
    claim(&mut a.engine, 2, 1_000, &old_main(1, true));
    claim(&mut a.engine, 2, u64::MAX, &old_main(2, true));
    assert_eq!(a.engine.old_page(), Some((true, id(1))));
}

/// The machine that served the page can be the one that was removed. The others have to
/// know that there was a page.
#[test]
fn the_old_choice_outlives_its_machine() {
    let (mut a, _, _) = trio();
    claim(&mut a.engine, 2, 1_000, &old_main(3, true));
    a.engine.remove(&"gamma".parse().unwrap(), 2_000).unwrap();
    assert_eq!(a.engine.old_page(), Some((true, id(3))));
    assert!(!a.engine.is_own_member(id(3)));
    assert!(a.engine.is_own_member(id(2)));
}

#[test]
fn an_old_request_is_open_until_it_was_closed() {
    let (mut a, _) = pair();
    assert!(!a.engine.asked_for_role(0));
    let request = claim(&mut a.engine, 2, 1_000, &ask(2, 1));
    claim(&mut a.engine, 2, 1_000, &answer(request, true, true));
    assert!(a.engine.asked_for_role(0));
    // One from long ago ended with the version that asked.
    assert!(!a.engine.asked_for_role(FAR));
    let mut a = a.restart();
    assert!(a.engine.asked_for_role(0));
    claim(&mut a.engine, 2, 1_000, &close(request, RoleEnd::Done));
    assert!(!a.engine.asked_for_role(0));
}

#[test]
fn a_guest_has_no_say_about_the_page_of_others() {
    let (mut a, mut b, _) = office();
    claim(&mut a.engine, 3, 1_000, &old_main(1, true));
    let before = view(&a.engine);
    let chosen = a.engine.last_lead().unwrap().chosen;
    for event in [
        old_main(2, true),
        old_main(1, false),
        Event::LeadPlace { machine: id(2) },
        ask(1, 2),
        Event::LeadWait { chosen },
    ] {
        claim(&mut a.engine, 2, 2_000, &event);
    }
    assert_eq!(view(&a.engine), before);
    let a = a.restart();
    assert_eq!(view(&a.engine), before);

    let owner = Err(EngineError::OwnerOnly);
    assert_eq!(b.engine.wait_for_lead(1_000), owner);
    assert!(!a.engine.is_own_member(id(2)));
    assert_eq!(b.engine.old_page(), None);
}

/// Nor does one that the Human's own machine names count, if it is not theirs.
#[test]
fn an_old_choice_of_a_guests_machine_does_not_count() {
    let (mut a, _, _) = office();
    claim(&mut a.engine, 3, 1_000, &old_main(2, true));
    assert_eq!(a.engine.old_page(), None);
}

#[test]
fn waiting_ends_with_the_choice_it_is_about() {
    let (mut a, mut b) = pair();
    let mut nobody = machine(1);
    nobody.engine.found("alpha".parse().unwrap(), 1).unwrap();
    nobody.engine.wait_for_lead(1_000).unwrap();
    assert_eq!(nobody.engine.waits_since(), None);

    sync(&mut a.engine, &mut b.engine);
    b.engine.wait_for_lead(5_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 6_000);
    let mut a = a.restart();
    assert_eq!(a.engine.waits_since(), Some(5_000));
    // It came back and left again, and the Human waits again.
    a.engine.wait_for_lead(9_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 9_000);
    assert_eq!(b.engine.waits_since(), Some(9_000));
    let two = "two@beta".parse().unwrap();
    b.engine.set_lead(&two, 9_500).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 9_500);
    assert_eq!(a.engine.waits_since(), None);

    // A clock that is ahead must not make the wait seem to begin later.
    let (mut a, _) = pair();
    let chosen = a.engine.last_lead().unwrap().chosen;
    claim(&mut a.engine, 2, FAR, &Event::LeadWait { chosen });
    assert_eq!(a.engine.waits_since(), Some(1_000));
}
