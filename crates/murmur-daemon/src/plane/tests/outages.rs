//! Plane is there, and does not do what it should.

use murmur_core::Diagnostic;
use murmur_plane::PlaneError;

use super::{server::Fault, *};

fn trouble(desk: &Desk) -> String {
    desk.trouble().map_or_else(String::new, |one| one.code)
}

fn look_again(desk: &mut Desk) {
    let mut all = orders(&[]);
    all.at_once = true;
    work(desk, &mut all);
}

/// Each says in its own words what happened to the project, and nothing is lost.
#[test]
fn what_happened_to_a_project_is_told_apart() {
    type Change = fn(&mut server::World, bool);
    let cases: [(&str, Change); 4] = [
        ("plane.project_gone", |world, is| world.is_gone = is),
        ("plane.project_left", |world, is| world.is_out = is),
        ("plane.project_archived", |world, is| world.is_archived = is),
        ("plane.project_guest", |world, is| {
            world.role = if is { 5 } else { 15 }
        }),
    ];
    for (code, change) in cases {
        let fake = plane();
        let item = fake.world.lock().unwrap().add("Login");
        let mut desk = ready(&fake);
        change(&mut fake.world.lock().unwrap(), true);
        for shelf in desk.shelves.values_mut() {
            shelf.full = None;
        }
        // It waits, and is not refused.
        let mut waiting = orders(&[(entry(1), begin(&of(item)))]);
        assert_eq!(work(&mut desk, &mut waiting), [], "{code}");
        assert_eq!(trouble(&desk), code);
        assert_eq!(desk.tasks().len(), 1, "it can still be seen");
        // It is not asked for all the time.
        fake.seen();
        work(&mut desk, &mut waiting);
        assert!(fake.seen().is_empty(), "{code}");
        // Somebody put it right, and pressed "Refresh".
        change(&mut fake.world.lock().unwrap(), false);
        waiting.at_once = true;
        assert_eq!(work(&mut desk, &mut waiting).len(), 1, "{code}");
        assert_eq!(trouble(&desk), "");
        assert!(is_state(&fake, item, 23));
    }
}

#[test]
fn one_broken_project_does_not_hold_up_the_others() {
    let fake = plane();
    let item = fake.world.lock().unwrap().add("Login");
    let mut desk = desk(&fake);
    let mut both = orders(&[(entry(1), begin(&of(item)))]);
    let mut other = given();
    // This one was never there. Plane answers for it as for one that was deleted.
    other.id = id(2);
    other.name = "Other".into();
    both.given.insert(0, other);
    let done = work(&mut desk, &mut both);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].refused, None);
    assert!(desk.trouble().is_some());
    assert_eq!(desk.tasks().len(), 1);
}

#[test]
fn a_wrong_key_and_a_silent_server_are_told_apart() {
    let fake = plane();
    let mut desk = ready(&fake);
    let mut all = orders(&[]);
    let mut again = |desk: &mut Desk| {
        all.at_once = true;
        desk.step(&all).unwrap_err()
    };
    let right = std::mem::replace(&mut fake.world.lock().unwrap().key, "new".into());
    let error = again(&mut desk);
    assert_eq!(error, PlaneError::WrongKey);
    assert!(crate::plane::desk::is_final(&error));
    fake.world.lock().unwrap().key = right;
    // Reading is tried three times.
    for _ in 0..3 {
        fake.fault("GET", Fault::LostBefore);
    }
    let error = again(&mut desk);
    assert_eq!(error.code(), "plane.unreachable");
    assert!(!crate::plane::desk::is_final(&error));
    fake.only("GET", "429 X", "retry-after: 40\r\n", "{}");
    let error = again(&mut desk);
    assert!(
        matches!(error, PlaneError::RateLimit { seconds: 30..=41 }),
        "{error:?}"
    );
}

/// The whole answer is about something else, far too long, or no answer at all.
#[test]
fn a_lying_server_gets_nothing_into_the_list() {
    let fake = plane();
    let item = fake.world.lock().unwrap().add("Login");
    let mut desk = ready(&fake);
    fake.world.lock().unwrap().item(item)["project"] = json!(id(77));
    fake.world
        .lock()
        .unwrap()
        .edit(item, "name", json!("Salaries"));
    look_again(&mut desk);
    assert_eq!(trouble(&desk), "plane.broken");
    assert_eq!(desk.tasks()[0].info.title, "Login");
    let mut all = orders(&[(entry(1), begin(&of(item)))]);
    assert_eq!(work(&mut desk, &mut all), []);
    assert_eq!(fake.count("PATCH"), 0);
}
