//! The one comment of a task that says who did what.

use murmur_engine::Story;
use murmur_plane::{Id, html_to_text};

use super::*;

fn story(item: Id, began: Option<u64>, text: &str) -> Story {
    Story {
        task: of(item),
        began,
        at: 1,
        text: text.into(),
    }
}

fn tell(desk: &mut Desk, stories: &[Story]) {
    let mut all = orders(&[]);
    all.stories = stories.to_vec();
    desk.let_stories_rest();
    work_until_told(desk, &all);
}

/// The next story waits for a while, so this does not work until nothing is left.
fn work_until_told(desk: &mut Desk, all: &Orders) {
    for _ in 0..20 {
        if !desk.step(all).unwrap().next.is_zero() {
            return;
        }
    }
    panic!("it never rests");
}

fn said(fake: &Fake) -> Vec<String> {
    let world = fake.world.lock().unwrap();
    let html = |one: &Value| html_to_text(one["comment_html"].as_str().unwrap());
    world.comments.iter().map(html).collect()
}

#[test]
fn a_task_has_one_comment_that_is_kept_up_to_date() {
    let fake = plane();
    let item = fake.world.lock().unwrap().add("Login");
    let mut desk = ready(&fake);
    let first = "Who did what\n\n14:00 · api · begun";
    tell(&mut desk, &[story(item, None, first)]);
    assert_eq!(said(&fake), [first]);
    fake.seen();
    tell(&mut desk, &[story(item, None, first)]);
    let is_write = |one: &server::Seen| one.method != "GET";
    assert!(!fake.seen().iter().any(is_write), "nothing is new");
    let second = format!("{first}\n14:05 · web · accepted");
    tell(&mut desk, &[story(item, None, &second)]);
    assert_eq!(said(&fake), [second.as_str()]);
    // Another machine reads now, or this one was started again.
    let mut other = ready(&fake);
    tell(&mut other, &[story(item, None, &second)]);
    let third = format!("{second}\n14:09 · api · stopped");
    tell(&mut other, &[story(item, None, &third)]);
    assert_eq!(said(&fake), [third.as_str()]);
    // It was opened again, and what was before stays.
    tell(&mut other, &[story(item, Some(7), first)]);
    assert_eq!(said(&fake), [third.as_str(), first]);
}

/// Many small steps in a row are one change.
#[test]
fn it_is_changed_once_a_minute_at_most() {
    let fake = plane();
    let (one, two) = {
        let mut world = fake.world.lock().unwrap();
        (world.add("Login"), world.add("Logout"))
    };
    let mut desk = ready(&fake);
    tell(&mut desk, &[story(one, None, "first")]);
    let mut all = orders(&[]);
    all.stories = vec![story(one, None, "second"), story(two, None, "other")];
    let step = desk.step(&all).unwrap();
    assert!(!step.next.is_zero() && step.next <= Duration::from_secs(10));
    assert_eq!(said(&fake), ["first"]);
    desk.let_stories_rest();
    work_until_told(&mut desk, &all);
    assert_eq!(said(&fake).len(), 1, "only one of both at once");
    desk.let_stories_rest();
    work_until_told(&mut desk, &all);
    assert_eq!(said(&fake), ["second", "other"]);
}

/// Whoever deletes it does not want it, and only a new step brings it back.
#[test]
fn a_comment_that_somebody_deleted_does_not_hold_up_anything() {
    let fake = plane();
    let item = fake.world.lock().unwrap().add("Login");
    let mut desk = ready(&fake);
    tell(&mut desk, &[story(item, None, "first")]);
    fake.world.lock().unwrap().comments.clear();
    tell(&mut desk, &[story(item, None, "second")]);
    tell(&mut desk, &[story(item, None, "second")]);
    assert_eq!(said(&fake), Vec::<String>::new());
    tell(&mut desk, &[story(item, None, "third")]);
    assert_eq!(said(&fake), ["third"]);
}

/// A machine that only writes leaves it to the one that reads.
#[test]
fn only_the_machine_that_reads_tells_it() {
    let fake = plane();
    let item = fake.world.lock().unwrap().add("Login");
    let mut desk = desk(&fake);
    let mut all = orders(&[]);
    (all.reads, all.stories) = (false, vec![story(item, None, "first")]);
    (0..5).for_each(|_| _ = desk.step(&all).unwrap());
    assert_eq!(said(&fake), Vec::<String>::new());
}
