//! The list of machines and the page of one: its load, its disks, its terminals.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    Area, Change, ChangeInfo, ControlAsk, DiskAsk, LocalAsk, MachineTopic, Request, SshAsk,
    StartFolders,
};
use support::{
    State, data,
    look::{enabled, nth},
    stage::Stage,
};

const TALL: (f32, f32) = (1280.0, 4_000.0);

fn state() -> State {
    let mut state = data::busy();
    for machine in &mut state.status.machines {
        machine.online = true;
    }
    state
}

/// With a PIN, which another machine wants to see.
fn unlocked() -> Stage {
    unlocked_in(state())
}

fn unlocked_in(mut state: State) -> Stage {
    state.pin = Some("1234".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Machines");
    stage.reach("Unlock");
    stage.write("1234");
    stage.key(Key::Enter);
    stage.wait_for("Disk almost full");
    stage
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

/// Each yes for a machine, or its end.
fn permits(stage: &Stage) -> Vec<(String, bool, Vec<Area>)> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Control(ControlAsk::Permit {
            machine,
            allowed,
            parts,
            ..
        }) => Some((machine.to_string(), allowed, parts)),
        _ => None,
    })
    .collect()
}

/// What machines were asked to change, and whether the Human was sure.
fn changes(stage: &Stage) -> Vec<(Request, bool)> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Control(ControlAsk::Do { change, sure, .. }) => Some((*change, sure)),
        _ => None,
    })
    .collect()
}

#[test]
fn the_list_says_what_needs_a_look_and_how_busy_each_is() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.view("Machines");
    stage.wait_for("Disk almost full");
    for one in ["CPU", "Memory", "Disk", "this machine"] {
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
    assert!(stage.shows("macOS does not give"));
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
    let is_start = |one: &MachineTopic| matches!(one, MachineTopic::Disk(DiskAsk::Scan { .. }));
    // It waits for the answer to the question before, and takes no click until then.
    let start = Instant::now();
    while !topics(&stage).iter().any(is_start) {
        assert!(start.elapsed() < Duration::from_secs(30), "no scan");
        stage.reach("Scan the disk with your files");
    }
    stage.wait_for("Scanning /");
    assert!(stage.shows("Stop"));
    stage.wait_for("By kind");
    stage.reach("Open home, ");
    stage.wait_for("Back to /");
    assert!(!stage.shows("Delete") && !stage.shows("Remove file"));
}

#[test]
fn a_terminal_opens_there_and_is_forbidden_after_a_question() {
    let mut stage = unlocked();
    stage.machine("build-box");
    stage.wait_for("Open a terminal");
    stage.click("Open a terminal");
    assert!(matches!(
        &ssh(&stage)[..],
        [SshAsk::Window { machine, on: None }] if machine.as_str() == "build-box"
    ));
    stage.reach("Forbid terminals");
    assert!(permits(&stage).is_empty(), "it asks first");
    stage.click("Forbid");
    stage.wait_for("Not allowed yet");
    assert_eq!(
        permits(&stage),
        [("build-box".into(), false, vec![Area::Ssh])]
    );
    stage.reach("Allow terminals");
    assert!(stage.shows("Allow your other machines to work on build-box?"));
}

#[test]
fn another_machine_is_set_once_it_allows_that() {
    let mut stage = unlocked();
    stage.machine("laptop");
    stage.wait_for("What your other machines may do here");
    assert!(stage.shows("Default password for new rooms") && stage.shows("side-project"));
    stage.reach("With buttons");
    assert!(changes(&stage).is_empty(), "nobody allowed it yet");
    assert!(stage.shows("Allow your other machines to work on laptop?"));
    stage.reach("Murmur password");
    stage.write("right");
    stage
        .window
        .get_all_by_label("Allow")
        .last()
        .unwrap()
        .click();
    stage.wait_for("Your other machines can work on laptop");
    stage.wait_for("Forbid: Change its settings");
    stage.reach("With buttons");
    stage.wait_for("Notifications changed on laptop");
    let popups = Request::SetPopups {
        popups: murmur_core::Popups::Buttons,
    };
    assert_eq!(changes(&stage), [(popups, false)]);
}

#[test]
fn what_ends_something_is_asked_twice() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.machine("desk");
    stage.wait_for("Check and repair");
    stage.reach("Restart murmur");
    stage.wait_for("Restart murmur on desk?");
    assert!(stage.shows("Its agents keep running."));
    stage.click("Restart");
    stage.wait_for("murmur starts again on desk");
    let restart = Request::Local(LocalAsk::Restart);
    assert_eq!(changes(&stage), [(restart.clone(), false), (restart, true)]);
    stage.reach("Look for problems");
    stage.wait_for("it is 40 seconds behind. Fix: turn on the time service");
}

#[test]
fn murmur_starts_at_login_or_not() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.setting("This machine");
    stage.reach("Open: Start murmur at login");
    stage.wait_for("If this is off, the machine is away after a restart");
    let row = stage.window.get_by_label("Start murmur at login").rect();
    let is_beside = |off: f32| (off - row.center().y).abs() < 30.0;
    let place =
        { stage.window.get_all_by_label("Off") }.position(|off| is_beside(off.rect().center().y));
    nth(&mut stage, "Off", place.unwrap());
    stage.wait_for("Do not start murmur at login on desk?");
    stage.click("Turn off");
    stage.wait_for("murmur does not start at login any more on desk");
    let off = Request::Local(LocalAsk::AtLogin { enabled: false });
    assert_eq!(changes(&stage), [(off.clone(), false), (off, true)]);

    // What cannot do it says why.
    stage.machine("build-box");
    stage.wait_for("This machine cannot do it");
    assert!(stage.shows("murmur cannot run as a service here"));
}

#[test]
fn a_limit_is_checked_before_it_is_sent() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.machine("desk");
    stage.wait_for("Change: History");
    stage.reach("Change: History");
    stage.wait_for("What desk keeps");
    assert!(!enabled(&stage, "Change"));
    stage.reach("Newest clips");
    stage.ctrl(Key::A);
    stage.write("50");
    stage
        .window
        .get_all_by_label("Change")
        .last()
        .unwrap()
        .click();
    stage.wait_for("Limits changed on desk");
    stage.wait_for("the newest 50 clips");
}

#[test]
fn the_offer_is_made_once() {
    let mut state = state();
    state.status.offers_permits = true;
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Inbox");
    assert!(stage.shows("Work here from your other machines?"));
    stage.reach("Not now");
    stage.wait_for("Not asked again");
    assert!(!stage.shows("Work here from your other machines?"));
    assert!(permits(&stage).is_empty());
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
    stage.view("Inbox");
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

#[test]
fn another_port_of_the_ssh_server_is_typed_in_place() {
    let mut stage = unlocked();
    stage.machine("build-box");
    stage.wait_for("Open a terminal");
    stage.reach("Change port");
    stage.wait_for("Port of the SSH server on build-box");
    stage.ctrl(Key::A);
    stage.write("70000");
    assert!(stage.shows("A port is a number from 1 to 65535"));
    stage.key(Key::Enter);
    assert!(ssh(&stage).is_empty(), "a wrong port goes nowhere");
    stage.ctrl(Key::A);
    stage.write("2222");
    stage.key(Key::Enter);
    stage.wait_for("Port changed");
    let asked = ssh(&stage);
    assert!(
        matches!(
            &asked[..],
            [SshAsk::Allow { machine, allowed: true, port: Some(2222), before: None, password: None }]
                if machine.as_str() == "build-box"
        ),
        "{asked:?}"
    );
}

#[test]
fn folders_for_new_agents_go_one_by_one() {
    let mut state = self::state();
    state.starting.allowed = vec!["desk".parse().unwrap()];
    state.starting.open.allow("desk", Area::Starts);
    state.starting.folders = StartFolders {
        list: vec!["/srv/one".into(), "/srv/two".into()],
        any: true,
    };
    let mut stage = unlocked_in(state);
    stage.machine("desk");
    stage.wait_for("Folders for new agents");
    stage.reach("Show: Folders for new agents");
    stage.wait_for("Where agents can start on desk");
    stage.wait_for("/srv/two");
    stage.click("Remove /srv/one");
    stage.wait_for("Agents cannot start in /srv/one on desk any more");
    stage.wait_for("Every folder");
    stage.click("Turn off: every folder");
    stage.wait_for("Agents cannot start in every folder on desk any more");
    let seen = stage.seen().into_iter();
    let kept: Vec<_> = seen
        .filter_map(|one| match one {
            Request::Control(ControlAsk::Permit {
                allowed: true,
                parts,
                folders: Some(folders),
                ..
            }) => Some((parts, folders.list, folders.any)),
            _ => None,
        })
        .collect();
    let two = vec!["/srv/two".to_owned()];
    let starts = vec![Area::Starts];
    let expected = [(starts.clone(), two.clone(), true), (starts, two, false)];
    assert_eq!(kept, expected);
}
