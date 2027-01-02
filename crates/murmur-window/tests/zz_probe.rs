#![allow(clippy::all, dead_code, unused)]
mod support;
use eframe::egui::{Key, Modifiers, accesskit::Role as Kind};
use egui_kittest::kittest::{By, NodeT, Queryable};
use murmur_proto::*;
use support::{State, board, cards, data, inbox, look::*, managed, stage::Stage};

fn show(stage: &Stage, what: &str) {
    println!("## {what}");
    for node in stage.window.query_all(By::new()) {
        let n = node.accesskit_node();
        let l = n.label().unwrap_or_default();
        let v = n.value().unwrap_or_default();
        if l.is_empty() && v.is_empty() {
            continue;
        }
        println!(
            "{:?}|{}|{}|{}{}",
            n.role(),
            l.replace('\n', "/"),
            v.replace('\n', "/"),
            if node.is_focused() { "FOCUS " } else { "" },
            if n.is_disabled() { "off" } else { "" }
        );
    }
    println!(
        "## seen {:?}",
        stage
            .seen()
            .iter()
            .filter(|r| !reads(r))
            .collect::<Vec<_>>()
    );
}
fn online() -> State {
    let mut s = data::busy();
    for m in &mut s.status.machines {
        m.online = true;
    }
    s
}

#[test]
fn port() {
    let mut state = online();
    state.pin = Some("1234".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), (1280.0, 4000.0));
    stage.view("Machines");
    stage.reach("Unlock");
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("Disk almost full");
    stage.machine("build-box");
    stage.wait_for("Open a terminal");
    stage.reach("Change port");
    stage.wait_for("Port of the SSH server on build-box");
    show(&stage, "port open");
    stage.ctrl(Key::A);
    stage.write("70000");
    show(&stage, "port typed");
}
fn plane_state(scenes: &[&str]) -> State {
    let mut state = data::busy();
    state.history.clear();
    state.status.approvals.clear();
    state.status.questions.clear();
    state.status.dialogs.clear();
    for scene in scenes {
        assert!(board::play(scene, &mut state.status), "{scene}");
    }
    state
}
#[test]
fn rename() {
    let mut stage = Stage::new(Some(plane_state(&["tasks"])), (1280.0, 3000.0));
    stage.open_plane();
    stage.wait_for("Your accounts");
    stage.reach("Rename: shop");
    show(&stage, "rename open");
    stage.ctrl(Key::A);
    stage.write("No Name");
    show(&stage, "rename typed");
    stage.key(Key::Enter);
    show(&stage, "rename entered");
}
#[test]
fn projects() {
    let mut stage = Stage::new(Some(plane_state(&["tasks"])), (1280.0, 3000.0));
    stage.open_plane();
    stage.wait_for("Projects of this room");
    stage.reach("Choose the projects");
    stage.wait_for("only to read, agents cannot work there");
    show(&stage, "projects");
    stage.reach("Save");
    show(&stage, "projects saved");
}
#[test]
fn disconnect() {
    let mut stage = Stage::new(Some(plane_state(&["tasks"])), SIZE);
    stage.open_plane();
    stage.reach("Disconnect: shop");
    let mut all = stage.window.get_all_by_label("Disconnect");
    all.next_back().unwrap().click();
    drop(all);
    stage.settle();
    show(&stage, "disconnect");
}
#[test]
fn locked_plane() {
    let mut state = plane_state(&[]);
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), SIZE);
    stage.open_plane();
    show(&stage, "locked plane");
}
fn at_a_limit(size: (f32, f32)) -> Stage {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    board::bounds::play(&mut state.status, data::now());
    Stage::new(Some(state), size)
}
#[test]
fn rule() {
    let mut stage = at_a_limit((1280.0, 6000.0));
    stage.view("Inbox");
    stage.reach("Let it end");
    stage.settle();
    show(&stage, "let it end");
}
#[test]
fn template() {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Rooms");
    stage.click("New room");
    stage.wait_for("Name of the room");
    stage.write("garden");
    stage.pick("Template: No template", "build");
    stage.reach("Create");
    stage.settle();
    show(&stage, "template");
}
#[test]
fn join() {
    let mut state = data::busy();
    state.status.approvals.clear();
    assert!(board::play("tasks", &mut state.status));
    state.status.proposals = vec![Proposal {
        key: "1a2b3c4d".into(),
        by: "reviewer@desk".parse().ok(),
        project: None,
        about: None,
        title: "Customers can pay by card".into(),
        text: "Why: many give up.".into(),
        at: 5,
        answer: None,
    }];
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Tasks");
    stage.click("Join it with a task that is there");
    show(&stage, "join");
}
#[test]
fn rooms() {
    let mut state = support::people::shared();
    assert!(board::play("way", &mut state.status));
    let mut stage = Stage::new(Some(state), SIZE);
    stage.press(Modifiers::ALT, Key::F);
    stage.click("All rooms");
    stage.reach("Words in messages");
    stage.write("settings page");
    stage.wait_for("In your other rooms");
    show(&stage, "all rooms");
}
#[test]
fn groups() {
    let mut state = support::people::shared();
    assert!(board::play("tasks", &mut state.status));
    state.status.dialogs = vec![cards::question(), cards::permission(9, "ls", false)];
    cards::add_device(&mut state.status);
    state.elsewhere[0].1.status.questions = vec![inbox::question(
        303,
        "reports",
        "Should the report round the numbers?",
    )];
    let stage = Stage::new(Some(state), (1280.0, 5000.0));
    show(&stage, "groups");
}
#[test]
fn ready() {
    let mut state = data::busy();
    assert!(board::play("tasks", &mut state.status));
    let mut stage = Stage::new(Some(state), (1280.0, 4800.0));
    stage.click_on("is not ready");
    show(&stage, "ready");
}
#[test]
fn page() {
    let mut state = cards::quiet();
    let page = state.status.roles.page.as_mut().unwrap();
    (page.machine, page.is_here) = (None, false);
    for one in &mut page.machines {
        one.online = false;
    }
    let mut stage = Stage::new(Some(state), (1280.0, 4800.0));
    stage.setting("Access");
    show(&stage, "page");
}
#[test]
fn password_note() {
    let mut stage = Stage::new(Some(online()), (1280.0, 4000.0));
    stage.machine("desk");
    stage.wait_for("Warn me");
    stage.click("Scan only one folder");
    stage.write("projects");
    stage.ctrl(Key::A);
    stage.write("/srv/shop");
    show(&stage, "scan typed");
    stage.click("Scan this folder");
    show(&stage, "scan");
}
#[test]
fn new_task() {
    let mut stage = Stage::new(Some(plane_state(&["tasks"])), SIZE);
    stage.view("Tasks");
    stage.click("New task");
    stage.write("People can read their bills");
    show(&stage, "new task");
}
#[test]
fn refused() {
    let mut state = data::busy();
    state.refuse = Some(data::failure("x.y", "no route", "it is off", "turn it on"));
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::N);
    stage.write("reviewer@desk");
    stage.key(Key::Enter);
    stage.write("Keep me");
    stage.key(Key::Enter);
    stage.click_on("Show details");
    stage.click("Dismiss");
    show(&stage, "refused");
}
#[test]
fn herdr_chat() {
    let mut stage = support::herdr::opened(support::herdr::state());
    stage.after(Key::W);
    stage.key(Key::ArrowDown);
    stage.key(Key::Enter);
    stage.wait_for("Pane: Frontend: settings page");
    stage.click_on("Monthly reports, reports@desk, working");
    show(&stage, "herdr reports");
}
#[test]
fn herdr_enter() {
    for herdr in [false, true] {
        let state = support::herdr::state();
        let mut stage = match herdr {
            true => support::herdr::opened(state),
            false => Stage::new(Some(state), (1400.0, 900.0)),
        };
        stage.view("Agents");
        show(&stage, "before enter");
        stage.key(Key::Enter);
        show(&stage, "after enter");
    }
}
