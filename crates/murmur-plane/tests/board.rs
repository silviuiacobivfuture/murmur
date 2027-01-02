//! The board, real and false. Both have to refuse and to answer the same.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{Fake, PROJECT, id};
use murmur_plane::{
    Board, BoardError, External, FalseBoard, Lists, Module, NewModule, NewWorkItem, PlaneBoard,
    PlaneError, Project, RelationKind, Watch, WorkItemChange,
};

fn external(id: &str) -> External {
    External {
        source: "murmur".into(),
        id: id.into(),
    }
}

fn new(title: &str) -> NewWorkItem {
    NewWorkItem {
        title: title.into(),
        external: Some(external(title)),
        ..NewWorkItem::default()
    }
}

fn module(name: &str) -> NewModule {
    NewModule {
        name: name.into(),
        status: Module::PLANNED,
        target: None,
        external: external(name),
    }
}

fn titled(title: &str) -> WorkItemChange {
    WorkItemChange {
        title: Some(title.into()),
        ..WorkItemChange::default()
    }
}

fn boards(fake: &Fake) -> [Box<dyn Board>; 2] {
    let project = id(PROJECT);
    let workspace = fake.plane().workspace("team").unwrap();
    [
        Box::new(PlaneBoard::new(workspace, [project])),
        Box::new(FalseBoard::new([(project, Lists::default())])),
    ]
}

#[test]
fn a_project_of_no_agent_is_never_reached() {
    let fake = Fake::start();
    for board in boards(&fake) {
        let item = board.create(id(PROJECT), &new("Login")).unwrap().value.item;
        fake.seen();
        let other = id(77);
        let refused = BoardError::NotAllowed(other);
        let about = Project {
            id: other,
            ..board.about(id(PROJECT)).unwrap()
        };
        fake.seen();
        assert_eq!(board.lists(&about, true), Err(refused.clone()));
        assert_eq!(board.changes(other, &Watch::new()), Err(refused.clone()));
        assert_eq!(board.item(other, item.id), Err(refused.clone()));
        assert_eq!(board.create(other, &new("x")), Err(refused.clone()));
        let update = board.update(other, &item, &titled("x"));
        assert_eq!(update, Err(refused.clone()));
        let comment = board.comment(other, item.id, "<p>x</p>", &external("c"));
        assert_eq!(comment, Err(refused.clone()));
        assert_eq!(board.label(other, "x", "#3f76ff"), Err(refused.clone()));
        assert_eq!(
            board.add_to_module(other, id(5), &[item.id]),
            Err(refused.clone())
        );
        assert_eq!(board.module(other, &module("x")), Err(refused.clone()));
        let status = board.set_module_status(other, id(5), Module::COMPLETED);
        assert_eq!(status, Err(refused.clone()));
        let after = board.comes_after(other, item.id, &[id(6)]);
        assert_eq!(after, Err(refused.clone()));
        assert_eq!(board.relations(other, item.id), Err(refused));
        assert!(fake.seen().is_empty(), "something was sent");
    }
}

#[test]
fn a_change_of_somebody_else_is_never_overwritten() {
    let fake = Fake::start();
    for board in boards(&fake) {
        let project = id(PROJECT);
        let seen = board.create(project, &new("Login")).unwrap().value.item;
        let first = board.update(project, &seen, &titled("Login works"));
        assert_eq!(first.unwrap().item.title, "Login works");
        // This one still knows the old title.
        let second = board.update(project, &seen, &titled("Log in"));
        let Err(BoardError::Changed { now, what }) = second else {
            panic!("{second:?}");
        };
        assert_eq!((now.title.as_str(), what), ("Login works", vec!["title"]));
        let there = board.item(project, seen.id).unwrap();
        assert_eq!(there.title, "Login works");
        assert!(board.update(project, &now, &titled("Log in")).is_ok());
    }
}

#[test]
fn nothing_is_made_twice() {
    let fake = Fake::start();
    for board in boards(&fake) {
        let project = id(PROJECT);
        let made = [(); 2].map(|()| board.create(project, &new("Login")).unwrap());
        assert_eq!(made.each_ref().map(|one| one.is_new), [true, false]);
        let item = made[0].value.item.id;
        assert_eq!(item, made[1].value.item.id);
        let said = [(); 2].map(|()| {
            let comment = board.comment(project, item, "<p>Done</p>", &external("c"));
            comment.unwrap()
        });
        assert_eq!(said.each_ref().map(|one| one.is_new), [true, false]);
        let without = NewWorkItem {
            external: None,
            ..new("Logout")
        };
        let refused = board.create(project, &without);
        let is_input = matches!(refused, Err(BoardError::Plane(PlaneError::Input(_))));
        assert!(is_input, "{refused:?}");
    }
}

#[test]
fn a_goal_has_one_module_and_an_order() {
    let fake = Fake::start();
    for board in boards(&fake) {
        let project = id(PROJECT);
        let [first, second] = ["Login", "Logout"]
            .map(|title| board.create(project, &new(title)).unwrap().value.item.id);
        let made = [(); 2].map(|()| board.module(project, &module("Accounts")).unwrap());
        assert_eq!(made.each_ref().map(|one| one.is_new), [true, false]);
        let of_goal = made[0].value.id;
        assert_eq!(of_goal, made[1].value.id);
        board
            .add_to_module(project, of_goal, &[first, second])
            .unwrap();
        let mut inside = board.module_items(project, of_goal).unwrap();
        inside.sort();
        assert_eq!(inside, [first, second]);
        let closed = board.set_module_status(project, of_goal, Module::COMPLETED);
        assert_eq!(closed.unwrap().status, Module::COMPLETED);
        board.comes_after(project, second, &[first]).unwrap();
        let of = |item| {
            let all = board.relations(project, item).unwrap();
            all.iter()
                .map(|one| (one.kind, one.item))
                .collect::<Vec<_>>()
        };
        assert_eq!(of(second), [(RelationKind::BlockedBy, first)]);
        assert_eq!(of(first), [(RelationKind::Blocking, second)]);
    }
}

#[test]
fn each_change_is_told_once() {
    let project = id(PROJECT);
    let board = FalseBoard::new([(project, Lists::default())]);
    let item = board.create(project, &new("Login")).unwrap().value.item;
    let first = board.changes(project, &Watch::new()).unwrap();
    assert_eq!(first.items.len(), 1);
    let none = board.changes(project, &first.watch).unwrap();
    assert!(none.items.is_empty() && none.gone.is_empty());
    board.edit(item.id, &titled("Logout"));
    let second = board.changes(project, &none.watch).unwrap();
    assert_eq!(second.items[0].title, "Logout");
    board.remove(item.id);
    let third = board.changes(project, &second.watch).unwrap();
    assert_eq!((third.items.len(), third.gone), (0, vec![item.id]));
    board.fail(PlaneError::WrongKey);
    let failed = board.changes(project, &third.watch);
    assert_eq!(failed, Err(BoardError::Plane(PlaneError::WrongKey)));
    assert!(board.changes(project, &third.watch).is_ok());
}
