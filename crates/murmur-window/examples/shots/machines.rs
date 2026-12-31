//! The machines, the page of one with a scan and its settings, and what is asked before
//! something changes, for a comparison with the page.

use eframe::egui;
use egui_kittest::kittest::Queryable;
use murmur_proto::{Request, WaitingChange};

use super::{
    Shots, open,
    support::{State, board, data, stage::Stage},
};

pub fn all(shots: &Shots) {
    for (width, height) in [
        (360.0, 5_200.0),
        (390.0, 5_200.0),
        (430.0, 5_200.0),
        (1280.0, 3_600.0),
    ] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let end = format!("{width}-{look}");
            let start = |state: State, height: f32| {
                let stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            let mut stage = start(state(), 900.0);
            stage.view("Machines");
            stage.wait_for("Disk almost full");
            shots.save(&mut stage, &format!("list-{end}"));
            page(shots, &mut start(state(), height), &end);
            sheets(shots, &mut start(state(), 844.0), &end);
        }
    }
}

fn state() -> State {
    let mut state = data::busy();
    assert!(board::play("tasks", &mut state.status));
    state.status.offers_permits = true;
    for machine in &mut state.status.machines {
        machine.online = machine.name.as_str() != "laptop";
    }
    state.status.waiting = vec![WaitingChange {
        id: "0a".into(),
        machine: "desk".parse().unwrap(),
        room: None,
        change: Request::SetFastSending { enabled: true },
        since: data::now() - 7_200_000,
        needs_pin: false,
        problem: None,
    }];
    state
}

fn page(shots: &Shots, stage: &mut Stage, end: &str) {
    stage.machine("desk");
    stage.wait_for("Scan the disk with your files");
    stage.reach("Scan the disk with your files");
    stage.wait_for("Scanning /");
    shots.save(stage, &format!("scanning-{end}"));
    stage.wait_for("By kind");
    stage.reach("Look for problems");
    stage.wait_for("it is 40 seconds behind");
    shots.save(stage, &format!("page-{end}"));
    stage.machine("build-box");
    stage.wait_for("What your other machines may do here");
    shots.save(stage, &format!("other-{end}"));
    stage.machine("laptop");
    shots.save(stage, &format!("offline-{end}"));
}

fn sheets(shots: &Shots, stage: &mut Stage, end: &str) {
    stage.machine("desk");
    stage.wait_for("Check and repair");
    for (name, title, picture) in [
        ("Restart murmur", "Restart murmur on desk?", "sure"),
        ("Change: Keeps", "What desk keeps", "edit"),
    ] {
        stage.reach(name);
        stage.wait_for(title);
        shots.save(stage, &format!("{picture}-{end}"));
        stage.window.get_all_by_label("Cancel").last().unwrap().click();
        stage.settle();
    }
}
