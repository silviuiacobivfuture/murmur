//! Looking for changes again and again.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::{Fake, Fault, id};
use murmur_core::Diagnostic;
use murmur_plane::{Changes, CommentChange, Id, InProject, Watch};
use serde_json::json;

fn look(project: &InProject, watch: &mut Watch) -> Changes {
    let changes = project.changes(watch, |_| true).unwrap();
    // It has to survive being stored.
    let stored = serde_json::to_string(&changes.watch).unwrap();
    *watch = serde_json::from_str(&stored).unwrap();
    changes
}

fn ids(changes: &Changes) -> Vec<Id> {
    changes.items.iter().map(|item| item.id).collect()
}

#[test]
fn everything_is_told_once() {
    let fake = Fake::start();
    let project = fake.project();
    let mut watch = Watch::new();
    assert!(look(&project, &mut watch).items.is_empty());
    let (a, b, c) = {
        let mut world = fake.world.lock().unwrap();
        (world.add("A"), world.add("B"), world.add("C"))
    };
    assert_eq!(ids(&look(&project, &mut watch)), [a, b, c]);
    fake.seen();
    assert!(look(&project, &mut watch).items.is_empty());
    assert_eq!(fake.seen().len(), 1);

    fake.world.lock().unwrap().edit(a, "name", json!("A2"));
    let changes = look(&project, &mut watch);
    assert_eq!(
        (ids(&changes), changes.items[0].title.as_str()),
        (vec![a], "A2")
    );
    {
        let mut world = fake.world.lock().unwrap();
        world.delete(b);
        world.item(c)["archived_at"] = json!("2026-03-02");
    }
    assert_eq!(look(&project, &mut watch).gone, [b, c]);
    fake.world.lock().unwrap().item(c)["archived_at"] = json!(null);
    let changes = look(&project, &mut watch);
    assert_eq!((ids(&changes), changes.gone.len()), (vec![c], 0));
}

/// Three pages of work items, most with the same time, whose order changes with
/// every request.
#[test]
fn equal_times_lose_and_repeat_nothing() {
    let fake = Fake::start();
    let project = fake.project();
    let all: BTreeSet<_> = {
        let mut world = fake.world.lock().unwrap();
        let time = world.tick();
        let mut all: BTreeSet<_> = (0..700).map(|_| world.add_at("same", &time)).collect();
        all.extend((0..500).map(|_| world.add("other")));
        all
    };
    let mut watch = Watch::new();
    let mut told = Vec::new();
    loop {
        let changes = project.changes(&watch, |_| false).unwrap();
        assert!(changes.gone.is_empty());
        told.extend(ids(&changes));
        watch = changes.watch;
        if !changes.has_more {
            break;
        }
    }
    assert_eq!(told.len(), 1200);
    assert_eq!(told.iter().copied().collect::<BTreeSet<_>>(), all);

    // Many get a new time at once, more than fit into the usual page.
    let some: BTreeSet<_> = all.iter().step_by(4).copied().collect();
    {
        let mut world = fake.world.lock().unwrap();
        let time = world.tick();
        for id in &some {
            world.item(*id)["updated_at"] = json!(time);
        }
    }
    let changes = project.changes(&watch, |_| false).unwrap();
    assert_eq!(changes.items.len(), 300);
    assert_eq!(ids(&changes).into_iter().collect::<BTreeSet<_>>(), some);
    fake.seen();
    let changes = project.changes(&changes.watch, |_| false).unwrap();
    assert!(changes.items.is_empty());
    assert_eq!(fake.seen().len(), 1);

    // Something at the far end disappears.
    let last = *all.iter().find(|id| !some.contains(id)).unwrap();
    fake.world.lock().unwrap().delete(last);
    let new = fake.world.lock().unwrap().add("new");
    let changes = project.changes(&changes.watch, |_| false).unwrap();
    assert_eq!((ids(&changes), changes.gone), (vec![new], vec![last]));
}

#[test]
fn a_late_time_is_noticed() {
    let fake = Fake::start();
    let project = fake.project();
    let early = fake.world.lock().unwrap().tick();
    let mut watch = Watch::new();
    fake.world.lock().unwrap().add("A");
    look(&project, &mut watch);
    // It was changed before A, but could only be seen after it.
    let late = fake.world.lock().unwrap().add_at("late", &early);
    assert_eq!(ids(&look(&project, &mut watch)), [late]);
}

#[test]
fn one_can_begin_at_a_moment() {
    let fake = Fake::start();
    let project = fake.project();
    let (old, moment, new) = {
        let mut world = fake.world.lock().unwrap();
        let old = world.add("old");
        world.comment(old, "<p>before</p>");
        let moment = world.tick();
        (old, moment, world.add("new"))
    };
    let mut watch = Watch::since(moment.parse().unwrap());
    let changes = look(&project, &mut watch);
    assert_eq!(ids(&changes), [new]);
    fake.world.lock().unwrap().comment(old, "<p>after</p>");
    let changes = look(&project, &mut watch);
    assert_eq!(ids(&changes), [old]);
    assert!(matches!(&changes.comments[..], [CommentChange::New(one)] if one.text.text == "after"));
}

#[test]
fn comments_are_told_once() {
    let fake = Fake::start();
    let project = fake.project();
    let mut watch = Watch::new();
    let item = fake.world.lock().unwrap().add("A");
    let first = fake.world.lock().unwrap().comment(item, "<p>one</p>");
    let changes = look(&project, &mut watch);
    assert!(matches!(&changes.comments[..], [CommentChange::New(one)] if one.id == first));

    fake.world.lock().unwrap().edit(item, "name", json!("B"));
    assert!(look(&project, &mut watch).comments.is_empty());

    project.change_comment(item, first, "<p>two</p>").unwrap();
    let second = fake.world.lock().unwrap().comment(item, "<p>three</p>");
    let changes = look(&project, &mut watch);
    assert!(matches!(&changes.comments[..],
        [CommentChange::Edited(a), CommentChange::New(b)] if a.id == first && b.id == second));

    project.delete_comment(item, first).unwrap();
    let changes = look(&project, &mut watch);
    assert_eq!(
        changes.comments,
        [CommentChange::Deleted { item, id: first }]
    );
}

#[test]
fn many_comments_come_in_parts() {
    let fake = Fake::start();
    let project = fake.project();
    for _ in 0..45 {
        let mut world = fake.world.lock().unwrap();
        let item = world.add("A");
        world.comment(item, "<p>x</p>");
    }
    let mut watch = Watch::new();
    let mut told = BTreeSet::new();
    for has_more in [true, true, false] {
        let changes = look(&project, &mut watch);
        assert_eq!(changes.has_more, has_more);
        for change in changes.comments {
            let CommentChange::New(comment) = change else {
                panic!("{change:?}");
            };
            assert!(told.insert(comment.id));
        }
    }
    assert_eq!(told.len(), 45);
}

#[test]
fn a_failure_loses_nothing() {
    let fake = Fake::start();
    let project = fake.project();
    let mut watch = Watch::new();
    look(&project, &mut watch);
    let item = fake.world.lock().unwrap().add("A");
    fake.fault("GET", Fault::None);
    for _ in 0..3 {
        fake.only("GET", "500 X", "", "");
    }
    let error = project.changes(&watch, |_| true).unwrap_err();
    assert!(error.is_temporary());
    assert_eq!(ids(&look(&project, &mut watch)), [item]);
}

#[test]
fn large_descriptions_are_read_in_smaller_parts() {
    let fake = Fake::start();
    let long = "x".repeat(3000);
    for _ in 0..30 {
        let item = fake.world.lock().unwrap().add("A");
        fake.world
            .lock()
            .unwrap()
            .edit(item, "description_html", json!(long));
    }
    let limits = murmur_plane::Limits {
        bytes: 20_000,
        ..common::quick()
    };
    let workspace = fake.plane_with(limits).workspace("team").unwrap();
    let changes = workspace
        .project(id(1))
        .changes(&Watch::new(), |_| false)
        .unwrap();
    assert_eq!(changes.items.len(), 30);
    // With one page of 20 too large as well, there are six of five.
    assert!(fake.seen().len() <= 10);
}

#[test]
fn an_archived_project_does_not_look_empty() {
    let fake = Fake::start();
    let project = fake.project();
    let mut watch = Watch::new();
    fake.world.lock().unwrap().add("A");
    look(&project, &mut watch);
    fake.world.lock().unwrap().is_archived = true;
    let error = project.changes(&watch, |_| true).unwrap_err();
    assert_eq!(error.code(), "plane.not_found");
    fake.world.lock().unwrap().is_archived = false;
    assert!(look(&project, &mut watch).gone.is_empty());
}
