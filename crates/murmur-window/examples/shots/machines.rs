//! The machines, the page of one with a scan and its settings, and what is asked before
//! something changes, for a comparison with the page.

use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable;

use super::{
    Shots, open,
    support::{State, board, data, stage::Stage},
};

pub fn all(shots: &Shots) {
    for (width, height) in [(360.0, 5_200.0), (1280.0, 3_600.0)] {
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
            ways(shots, &mut start(state(), 844.0), &end);
        }
    }
}

fn state() -> State {
    let mut state = data::busy();
    assert!(board::play("tasks", &mut state.status));
    assert!(board::play("afar", &mut state.status));
    for machine in &mut state.status.machines {
        machine.online = machine.name.as_str() != "laptop";
    }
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
    stage.wait_for("Now, ");
    shots.save(stage, &format!("other-{end}"));
    stage.machine("laptop");
    shots.save(stage, &format!("offline-{end}"));
}

fn sheets(shots: &Shots, stage: &mut Stage, end: &str) {
    stage.machine("desk");
    stage.wait_for("Check and repair");
    for (name, title, picture) in [
        ("Restart murmur", "Restart murmur on desk?", "sure"),
        ("Change: History", "What desk keeps", "edit"),
        (
            "Add Claude sessions",
            "These are the Claude sessions of desk",
            "claudes",
        ),
        (
            "Accept an invitation",
            "The invitation you received",
            "accept",
        ),
        ("Replace: Key of Plane", "Paste the key here", "key"),
    ] {
        stage.reach(name);
        stage.wait_for(title);
        shots.save(stage, &format!("{picture}-{end}"));
        stage.key(Key::Escape);
    }
}

/// Templates as files, and the help where no shortcut is set.
fn ways(shots: &Shots, stage: &mut Stage, end: &str) {
    let folder = std::env::temp_dir().join(format!("murmur-shots-{end}"));
    std::fs::create_dir_all(&folder).unwrap();
    let text = r#"{"murmur_template":1,"name":"garden","about":"For a shop that sells plants.",
        "purpose":"Sell plants online.","done":"A reviewer bought one in the test shop.",
        "rules":"Say what you change before you begin.\nNever touch the live shop.",
        "roles":[{"role":"worker","count":2,"hint":"Builds"}],"wishes":{"tasks":true}}"#;
    std::fs::write(folder.join("garden.json"), text).unwrap();
    stage.setting("This machine");
    stage.reach("Open: Start murmur at login");
    stage.view("Settings");
    shots.save(stage, &format!("settings-{end}"));
    stage.reach("Change");
    stage.write(&format!("{}/", folder.display()));
    stage.reach("Use this folder");
    stage.room("home");
    stage.reach("What it is for");
    stage.window.get_by_label("Add from a file").scroll_to_me();
    shots.save(stage, &format!("files-{end}"));
    stage.reach("Add from a file");
    stage.wait_for("garden.json");
    shots.save(stage, &format!("pick-{end}"));
    stage.click_on("garden.json");
    stage.wait_for("Save the template garden?");
    shots.save(stage, &format!("template-{end}"));
    stage.key(Key::Escape);
}
