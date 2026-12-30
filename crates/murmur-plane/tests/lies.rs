//! A server that answers about other things than it was asked for. Nothing of them
//! may come through the board, which reaches only the projects of the agents.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    Fake, PROJECT, id,
    plane::{open_project, state},
};
use murmur_plane::{
    Board, BoardError, External, NewWorkItem, PlaneBoard, PlaneError, Watch, WorkItemChange,
};
use serde_json::{Value, json};

fn board(fake: &Fake) -> PlaneBoard {
    PlaneBoard::new(fake.plane().workspace("team").unwrap(), [id(PROJECT)])
}

fn is_broken<T: std::fmt::Debug>(result: Result<T, BoardError>) {
    let is_it = matches!(&result, Err(BoardError::Plane(PlaneError::Broken { .. })));
    assert!(is_it, "{result:?}");
}

fn external() -> External {
    External {
        source: "murmur".into(),
        id: "1".into(),
    }
}

fn new() -> NewWorkItem {
    NewWorkItem {
        title: "Login works".into(),
        external: Some(external()),
        ..NewWorkItem::default()
    }
}

/// What the server says instead, for the next request with this method.
fn instead(fake: &Fake, method: &'static str, item: &Value) {
    fake.only(method, "200 OK", "", &item.to_string());
}

#[test]
fn work_of_another_project_never_comes_through() {
    let fake = Fake::start();
    let board = board(&fake);
    let (first, second) = {
        let mut world = fake.world.lock().unwrap();
        (world.add("Login"), world.add("Logout"))
    };
    let foreign = {
        let mut foreign = fake.world.lock().unwrap().item(first).clone();
        foreign["project"] = json!(id(77));
        foreign
    };
    let project = id(PROJECT);
    let known = board.item(project, first).unwrap();

    instead(&fake, "GET", &foreign);
    is_broken(board.item(project, first));
    // The right project, and another work item.
    let other = fake.world.lock().unwrap().item(second).clone();
    instead(&fake, "GET", &other);
    is_broken(board.item(project, first));
    // It is read before it is written, so nothing is written either.
    instead(&fake, "GET", &foreign);
    fake.seen();
    is_broken(board.update(project, &known, &WorkItemChange::default()));
    assert_eq!(fake.count("PATCH"), 0);
    instead(&fake, "PATCH", &foreign);
    let title = WorkItemChange {
        title: Some("Log in".into()),
        ..WorkItemChange::default()
    };
    is_broken(board.update(project, &known, &title));
    instead(&fake, "POST", &foreign);
    is_broken(board.create(project, &new()));
    fake.world.lock().unwrap().item(first)["project"] = json!(id(77));
    is_broken(board.changes(project, &Watch::new()));
    instead(&fake, "GET", &open_project(77, "Other"));
    is_broken(board.about(project));
}

/// The answer to a second attempt names the first one, which can be a lie too.
#[test]
fn a_conflict_that_names_another_project_is_not_believed() {
    let fake = Fake::start();
    let foreign = {
        let mut world = fake.world.lock().unwrap();
        let item = world.add("Salaries");
        world.item(item)["project"] = json!(id(77));
        world.item(item)["external_id"] = json!("1");
        world.item(item)["external_source"] = json!("murmur");
        item
    };
    is_broken(board(&fake).create(id(PROJECT), &new()));
    let text = json!({"error": "exists", "id": foreign}).to_string();
    fake.only("POST", "409 X", "", &text);
    is_broken(board(&fake).create(id(PROJECT), &new()));
}

#[test]
fn a_redirect_and_an_endless_answer_end_in_an_error() {
    let fake = Fake::start();
    let board = board(&fake);
    let project = id(PROJECT);
    let item = fake.world.lock().unwrap().add("Login");
    // To a project of nobody, on the same server and on another one.
    for to in ["/api/v1/workspaces/team/projects/", "https://evil.example/"] {
        fake.only("GET", "302 X", &format!("location: {to}\r\n"), "");
        fake.seen();
        let error = board.item(project, item).unwrap_err();
        let is_it = matches!(error, BoardError::Plane(PlaneError::Redirect { .. }));
        assert!(is_it, "{error:?}");
        assert_eq!(fake.seen().len(), 1, "it was followed");
    }
}

#[test]
fn a_survey_tells_what_a_key_opens() {
    let fake = Fake::start();
    {
        let mut world = fake.world.lock().unwrap();
        world.others.push(open_project(7, "Salaries"));
        world.states.push(state(23, "Doing", "started", 3.0));
        world.states.push(state(24, "In Review", "started", 4.0));
    }
    let survey = fake.plane().survey(Some("team"), &[id(PROJECT)]).unwrap();
    assert_eq!(survey.role, Some(murmur_plane::Role::Admin));
    assert_eq!(survey.people.len(), 2, "whoever is inactive is left out");
    let [own, open] = survey.projects.as_slice() else {
        panic!("{survey:?}");
    };
    assert!(own.writes() && !own.project.is_public);
    assert_eq!(own.started.len(), 2);
    assert_eq!(own.review(), Some(id(24)));
    assert!(!open.writes() && open.project.is_public && open.started.is_empty());
    fake.world.lock().unwrap().role = 5;
    let survey = fake.plane().survey(Some("team"), &[]).unwrap();
    assert!(!survey.projects[0].writes(), "a guest cannot write");
    let error = fake.plane().survey(Some("other"), &[]).unwrap_err();
    assert_eq!(error, PlaneError::NoWorkspace("other".into()));
    // Without a workspace only the server and the key are looked at.
    let survey = fake.plane().survey(None, &[]).unwrap();
    assert!(survey.projects.is_empty() && survey.role.is_none());
}
