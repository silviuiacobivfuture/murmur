//! Reading and writing, above all that nothing is made twice.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{Fake, Fault, id};
use murmur_core::Diagnostic;
use murmur_plane::{
    Change, External, NewWorkItem, PlaneError, Priority, RelationKind, Role, StateGroup,
    WorkItemChange,
};
use serde_json::json;

fn external(id: &str) -> Option<External> {
    Some(External {
        source: "murmur".into(),
        id: id.into(),
    })
}

fn new(title: &str, id: &str) -> NewWorkItem {
    NewWorkItem {
        title: title.into(),
        external: external(id),
        ..NewWorkItem::default()
    }
}

#[test]
fn everything_in_a_project_is_read() {
    let fake = Fake::start();
    let workspace = fake.plane().workspace("team").unwrap();
    let projects = workspace.projects().unwrap();
    assert_eq!(
        (projects[0].name.as_str(), projects[0].key.as_str()),
        ("Web", "WEB")
    );
    let project = workspace.project(projects[0].id);
    let states = project.states().unwrap();
    let groups: Vec<_> = states.iter().map(|state| state.group).collect();
    assert_eq!(
        groups,
        [
            StateGroup::Unstarted,
            StateGroup::Completed,
            StateGroup::Other
        ]
    );
    assert!(states[0].is_default);
    let members = project.members().unwrap();
    let can: Vec<_> = members.iter().map(|one| one.is_assignable()).collect();
    assert_eq!(can, [true, false, false]);
    assert_eq!(members[0].user.name, "A B");
    assert_eq!(
        project.modules().unwrap()[0].start.unwrap().to_string(),
        "2026-01-02"
    );
    assert_eq!(project.cycles().unwrap().len(), 1);

    let item = fake.world.lock().unwrap().add("Login");
    let html = "<p>Do <b>it</b></p>";
    fake.world
        .lock()
        .unwrap()
        .edit(item, "description_html", html.into());
    let found = project.item(item).unwrap();
    assert_eq!(
        (
            found.description.text.as_str(),
            found.description.html.as_str()
        ),
        ("Do it", html)
    );
    assert_eq!(found.updated.to_string(), "2026-03-01T00:00:02.000001Z");
    let name = format!("web-{}", found.number);
    assert_eq!(workspace.item(&name).unwrap(), found);
    assert_eq!(
        project.item(id(9)),
        Err(PlaneError::NotFound("this work item"))
    );
}

#[test]
fn a_work_item_is_created_once() {
    let fake = Fake::start();
    let project = fake.project();
    let wanted = NewWorkItem {
        description: Some("<p>x</p>".into()),
        priority: Priority::High,
        assignees: vec![id(10), id(11), id(99)],
        target: Some("2026-05-01".parse().unwrap()),
        ..new("Task", "1")
    };
    let first = project.create_item(&wanted).unwrap();
    assert!(first.is_new);
    assert_eq!(first.value.item.assignees, [id(10)]);
    assert_eq!(first.value.not_assigned, [id(11), id(99)]);
    assert_eq!(first.value.item.external, external("1"));
    let again = project.create_item(&wanted).unwrap();
    assert!(!again.is_new);
    assert_eq!(again.value.item.id, first.value.item.id);
    // Also if it is in the archive, where it is not listed.
    let day = "2026-04-01".into();
    fake.world.lock().unwrap().item(first.value.item.id)["archived_at"] = day;
    assert!(project.create_item(&wanted).unwrap().value.item.is_archived);
}

#[test]
fn a_lost_answer_never_makes_a_second_one() {
    let fake = Fake::start();
    let project = fake.project();
    let garbage = "HTTP/1.1 201 X\r\ncontent-length: 1\r\n\r\n{";
    let error = "HTTP/1.1 502 X\r\ncontent-length: 0\r\n\r\n";
    for (number, fault) in [
        Fault::LostAfter,
        Fault::Instead(garbage),
        Fault::Instead(error),
    ]
    .into_iter()
    .enumerate()
    {
        fake.fault("POST", fault);
        let number = number.to_string();
        let made = project.create_item(&new("Task", &number)).unwrap();
        assert!(!made.is_new);
        assert_eq!(made.value.item.external, external(&number));
        assert_eq!(fake.count("POST"), 1);
    }
    assert_eq!(fake.world.lock().unwrap().items.len(), 3);

    // It never arrived, which cannot be known; repeating it is safe.
    fake.fault("POST", Fault::LostBefore);
    let error = project.create_item(&new("Task", "9")).unwrap_err();
    assert_eq!(error.code(), "plane.unsure");
    assert!(!error.is_temporary());
    assert_eq!(fake.count("POST"), 1);
    assert!(project.create_item(&new("Task", "9")).unwrap().is_new);

    // Without an external ID there is nothing to look for.
    fake.fault("POST", Fault::LostAfter);
    let plain = NewWorkItem {
        external: None,
        ..new("Task", "")
    };
    assert_eq!(
        project.create_item(&plain).unwrap_err().code(),
        "plane.unsure"
    );
}

#[test]
fn a_work_item_is_changed() {
    let fake = Fake::start();
    let project = fake.project();
    let item = fake.world.lock().unwrap().add("Old");
    let parent = fake.world.lock().unwrap().add("Parent");
    let change = WorkItemChange {
        title: Some("New".into()),
        state: Some(id(21)),
        parent: Change::To(parent),
        start: Change::To("2026-01-02".parse().unwrap()),
        assignees: Some(vec![id(10)]),
        ..WorkItemChange::default()
    };
    fake.fault("PATCH", Fault::LostAfter);
    let written = project.change_item(item, &change).unwrap();
    assert_eq!(
        (written.item.title.as_str(), written.item.parent),
        ("New", Some(parent))
    );
    assert_eq!(written.item.start.unwrap().to_string(), "2026-01-02");
    let clear = WorkItemChange {
        parent: Change::Clear,
        assignees: Some(vec![]),
        ..WorkItemChange::default()
    };
    let written = project.change_item(item, &clear).unwrap();
    assert_eq!(
        (written.item.parent, written.item.assignees),
        (None, vec![])
    );
    let sent: Vec<_> = fake
        .seen()
        .into_iter()
        .filter(|one| one.method == "PATCH")
        .collect();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[1].body,
        serde_json::json!({"parent": null, "assignees": []})
    );

    // Whether a description arrived cannot be told, because Plane may alter it.
    let text = WorkItemChange {
        description: Some("<p>x</p>".into()),
        ..WorkItemChange::default()
    };
    fake.fault("PATCH", Fault::LostAfter);
    assert_eq!(
        project.change_item(item, &text).unwrap_err().code(),
        "plane.unsure"
    );
    project
        .change_item(item, &WorkItemChange::default())
        .unwrap();
    assert_eq!(fake.count("PATCH"), 1);

    fake.fault("DELETE", Fault::LostAfter);
    project.delete_item(item).unwrap();
    assert_eq!(
        project.delete_item(item).unwrap_err().code(),
        "plane.not_found"
    );
}

#[test]
fn the_history_tells_who_changed_a_text() {
    let fake = Fake::start();
    let item = {
        let mut world = fake.world.lock().unwrap();
        let item = world.add("A");
        world.edit_as(12, item, "name", json!("B"));
        world.edit_as(11, item, "description_html", json!("<p>one</p>"));
        world.edit_as(11, item, "description_html", json!("<p>two</p>"));
        world.edit_as(10, item, "labels", json!([]));
        world.comment(item, "<p>said</p>");
        item
    };
    let history = fake.project().history(item).unwrap();
    assert!(history.is_whole);
    let all: Vec<_> = history.acts.iter().collect();
    assert_eq!(all.len(), 3, "a comment is none: {all:?}");
    assert_eq!((all[0].field.as_str(), all[0].by), ("labels", Some(id(10))));
    // Plane keeps the first of several, and the time of the last.
    assert_eq!(
        (all[1].value.as_str(), all[1].by),
        ("<p>one</p>", Some(id(11)))
    );
    assert!(all[1].is_text() && all[1].at > all[2].at);
    assert_eq!((all[2].value.as_str(), all[2].by), ("B", Some(id(12))));
}

#[test]
fn comments_are_written_once() {
    let fake = Fake::start();
    let project = fake.project();
    let item = fake.world.lock().unwrap().add("A");
    let other = fake.world.lock().unwrap().add("B");
    let external = external("c1");
    fake.fault("POST", Fault::LostAfter);
    let first = project
        .create_comment(item, "<p>hi</p>", external.as_ref())
        .unwrap();
    let again = project
        .create_comment(item, "<p>hi</p>", external.as_ref())
        .unwrap();
    assert_eq!(first, again);
    let error = project
        .create_comment(other, "<p>hi</p>", external.as_ref())
        .unwrap_err();
    assert_eq!(error.code(), "plane.conflict");
    fake.fault("PATCH", Fault::LostAfter);
    let changed = project
        .change_comment(item, first.value.id, "<p>ho</p>")
        .unwrap();
    assert_eq!(changed.text.text, "ho");
    assert_eq!(project.comments(item).unwrap(), [changed]);
    project.delete_comment(item, first.value.id).unwrap();
    assert!(project.comments(item).unwrap().is_empty());
}

#[test]
fn relations_and_modules() {
    let fake = Fake::start();
    let project = fake.project();
    let (a, b) = {
        let mut world = fake.world.lock().unwrap();
        (world.add("A"), world.add("B"))
    };
    fake.fault("POST", Fault::LostAfter);
    project.relate(a, RelationKind::BlockedBy, &[b]).unwrap();
    project.relate(a, RelationKind::BlockedBy, &[b]).unwrap();
    let relations = project.relations(a).unwrap();
    assert_eq!(
        (relations[0].kind, relations[0].item),
        (RelationKind::BlockedBy, b)
    );
    let error = project.relate(a, RelationKind::Blocking, &[b]).unwrap_err();
    assert_eq!(error.code(), "plane.conflict");
    assert!(project.relate(a, RelationKind::Blocking, &[a]).is_err());

    fake.fault("POST", Fault::LostAfter);
    project.add_to_module(id(30), &[a]).unwrap();
    assert_eq!(project.module_items(id(30)).unwrap(), [a]);
    let error = project.add_to_module(id(30), &[id(9)]).unwrap_err();
    assert_eq!(error.code(), "plane.not_found");
    project.remove_from_module(id(30), a).unwrap();
    assert!(project.module_items(id(30)).unwrap().is_empty());
    assert!(project.cycle_items(id(40)).unwrap().is_empty());
}

#[test]
fn labels_and_members() {
    let fake = Fake::start();
    let project = fake.project();
    fake.fault("POST", Fault::LostAfter);
    let label = project.create_label("agent", "#3f76ff").unwrap();
    let again = project.create_label("agent", "#000000").unwrap();
    assert_eq!((again.is_new, &again.value), (false, &label.value));
    let changed = project
        .change_label(label.value.id, "role", "#000000")
        .unwrap();
    assert_eq!(project.labels().unwrap(), [changed]);
    project.delete_label(label.value.id).unwrap();
    assert!(project.create_label("x", "red").is_err());

    let added = project.add_member(id(50), Role::Member).unwrap();
    assert_eq!((added.id, added.is_new), (Some(id(77)), true));
    project.remove_member(id(77)).unwrap();
    assert!(!project.add_member(id(10), Role::Admin).unwrap().is_new);
    for (user, role) in [(12, Role::Member), (10, Role::Member)] {
        let error = project.add_member(id(user), role).unwrap_err();
        assert_eq!(error.code(), "plane.unsupported");
    }
    fake.fault("POST", Fault::LostAfter);
    let added = project.add_member(id(51), Role::Member).unwrap();
    assert_eq!((added.id, added.is_new), (None, false));
}

#[test]
fn what_cannot_be_right_is_not_sent() {
    let fake = Fake::start();
    let project = fake.project();
    let day = |text: &str| Some(text.parse().unwrap());
    for bad in [
        new("", "1"),
        new("a\nb", "1"),
        new(&"x".repeat(256), "1"),
        new("Task", ""),
        new("Task", " 1"),
        NewWorkItem {
            start: day("2026-02-02"),
            target: day("2026-02-01"),
            ..new("Task", "1")
        },
    ] {
        assert_eq!(project.create_item(&bad).unwrap_err().code(), "plane.input");
    }
    assert!(fake.seen().is_empty());
}
