//! The list of machines and the page of one: its load, its disks, its terminals.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    Change, ChangeInfo, DiskAsk, MachineTopic, Request, SshAsk,
};
use support::{State, data, stage::Stage};

const TALL: (f32, f32) = (1280.0, 4_000.0);

fn state() -> State {
    let mut state = data::busy();
    for machine in &mut state.status.machines {
        machine.online = true;
    }
    state
}

fn topics(stage: &Stage) -> Vec<MachineTopic> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Machine(ask) => Some(ask.about),
        _ => None,
    })
    .collect()
}

fn ssh(stage: &Stage) -> Vec<SshAsk> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Ssh(ask) if !matches!(ask, SshAsk::Look { .. }) => Some(ask),
        _ => None,
    })
    .collect()
}

#[test]
fn the_list_says_what_needs_a_look_and_how_busy_each_is() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.view("Machines");
    stage.wait_for("The disk / is almost full");
    for one in ["CPU", "Memory", "Disk", "This machine"] {
        assert!(stage.shows(one), "{one}");
    }
}

#[test]
fn nobody_is_asked_while_nobody_looks() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.view("Agents");
    stage.settle();
    let live = |stage: &Stage| {
        let topics = topics(stage).into_iter();
        topics
            .filter(|one| matches!(one, MachineTopic::Live { .. } | MachineTopic::History))
            .count()
    };
    assert_eq!(live(&stage), 0);
    stage.machine("desk");
    stage.wait_for("Processor");
    assert!(live(&stage) > 0);
}

#[test]
fn the_page_shows_values_and_says_what_is_not_known() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.machine("build-box");
    stage.wait_for("Processor");
    for one in [
        "Memory",
        "Largest programs",
        "Graphics card",
        "Kernel",
        "Warn me",
    ] {
        stage.wait_for(one);
    }
    stage.machine("laptop");
    stage.wait_for("Processor");
    assert!(stage.shows("none"));
}

#[test]
fn the_arrow_keys_read_the_graph() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.machine("desk");
    stage.wait_for("Processor over time");
    assert!(stage.shows("Now, "));
    let graph = "Processor over time";
    stage.window.get_by_label(graph).focus();
    stage.settle();
    stage.key(Key::Home);
    assert!(!stage.shows("Now, "));
}

#[test]
fn a_disk_is_scanned_and_opened_level_by_level() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.machine("desk");
    stage.wait_for("Scan the disk with your files");
    stage.reach("Scan the disk with your files");
    let is_start = |one: &MachineTopic| matches!(one, MachineTopic::Disk(DiskAsk::Scan { .. }));
    assert!(topics(&stage).iter().any(is_start));
    stage.wait_for("Scanning /");
    assert!(stage.shows("Stop"));
    stage.wait_for("By kind");
    stage.reach("Open home, ");
    stage.wait_for("Back to /");
    assert!(!stage.shows("Delete") && !stage.shows("Remove file"));
}

#[test]
fn a_terminal_opens_there_and_is_forbidden_after_a_question() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.machine("build-box");
    stage.wait_for("Open a terminal");
    stage.click("Open a terminal");
    assert!(matches!(
        &ssh(&stage)[..],
        [SshAsk::Window { machine, on: None }] if machine.as_str() == "build-box"
    ));
    stage.reach("Forbid terminals");
    assert_eq!(ssh(&stage).len(), 1, "it asks first");
    stage.click("Forbid");
    stage.wait_for("Not allowed yet");
    stage.reach("Allow");
    assert!(stage.shows("Allow terminals on build-box?"));
    stage.key(Key::Enter);
    assert_eq!(ssh(&stage).len(), 2, "Enter is never yes at once");
    stage.reach("Allow");
    stage.window.get_all_by_label("Allow").last().unwrap().click();
    stage.wait_for("Terminals on build-box are allowed");
}

#[test]
fn a_command_of_an_agent_is_shown_in_full() {
    let command = "cargo test --workspace && rm -rf /srv/builds/old && echo done";
    let mut state = state();
    let mut info = change();
    info.change = Some(Change::Run {
        machine: "build-box".parse().unwrap(),
        command: command.into(),
        folder: Some("/srv/builds".into()),
        user: "ann".into(),
    });
    state.status.changes = vec![info];
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Home");
    for one in [
        "wants to run a command",
        "One command on build-box",
        "as ann, in /srv/builds",
        command,
    ] {
        assert!(stage.shows(one), "{one}");
    }
    stage.click("Look and allow");
    assert!(stage.shows("Allow once") && stage.shows("Deny") && stage.shows(command));
}

fn change() -> ChangeInfo {
    let mut state = data::busy();
    support::managed::managed(&mut state.status);
    state.status.changes.remove(0)
}
