//! What is set for one machine in place: the port of its SSH server, and the folders where
//! agents can start.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    Area, ControlAsk, DiskAsk, MachineAsk, MachineTopic, Request, SshAsk, StartFolders,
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

fn ssh(stage: &Stage) -> Vec<SshAsk> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Ssh(ask) if !matches!(ask, SshAsk::Look { .. }) => Some(ask),
        _ => None,
    })
    .collect()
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
    stage.click("Allow one more folder");
    stage.write("/srv/three");
    stage.click("Allow this folder");
    stage.wait_for("Agents can start in /srv/three on desk now");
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
    let three = vec!["/srv/two".to_owned(), "/srv/three".to_owned()];
    let expected = [
        (starts.clone(), two.clone(), true),
        (starts.clone(), two, false),
        (starts, three, false),
    ];
    assert_eq!(kept, expected);
}

fn topics(stage: &Stage) -> Vec<MachineTopic> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Machine(MachineAsk { about, .. }) => Some(about),
        _ => None,
    })
    .collect()
}

#[test]
fn another_share_warns_and_one_folder_is_scanned() {
    let mut stage = Stage::new(Some(state()), TALL);
    stage.machine("desk");
    stage.wait_for("Warn me");
    stage.click("Scan only one folder");
    stage.write("projects");
    stage.click("Scan this folder");
    let is_scan = |one: &MachineTopic| matches!(one, MachineTopic::Disk(DiskAsk::Scan { place: Some(place) }) if place == "/srv/shop");
    stage.click("Scan only one folder");
    stage.ctrl(Key::A);
    stage.write("/srv/shop");
    stage.click("Scan this folder");
    assert_eq!(topics(&stage).iter().filter(|one| is_scan(one)).count(), 1);
    // That of a disk is above that of the memory.
    let other = stage.window.get_all_by_label("Other").next().unwrap();
    other.click();
    stage.settle();
    stage.click("Percent");
    stage.write("95");
    stage.click("Warn at this share");
    stage.click("Percent");
    stage.ctrl(Key::A);
    stage.write("15");
    stage.click("Warn at this share");
    let set: Vec<_> = topics(&stage)
        .into_iter()
        .filter_map(|one| match one {
            MachineTopic::SetWarnings(limits) => Some(limits.disk),
            _ => None,
        })
        .collect();
    assert_eq!(set, [150]);
}
