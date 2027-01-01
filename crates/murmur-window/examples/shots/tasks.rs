//! Tasks, Plane, different versions and the notice of a new one, at the widths
//! of a phone, a tablet and a computer, for a comparison with the page.

#[path = "way.rs"]
pub mod way;

use eframe::egui::{self, Key};

use super::{
    Shots, Stage, open,
    support::{State, board, data, look::choose},
};

pub fn all(shots: &Shots) {
    for (width, height) in [(390.0, 844.0), (700.0, 900.0), (1280.0, 800.0)] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let end = format!("{width}-{look}");
            let start = |scenes: &[&str]| {
                let stage = open(Some(state(scenes)), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            tasks(shots, &start, &end);
            steps(shots, &start, &end);
            connected(shots, &start, &end);
            versions(shots, &start, &end);
            // Tall enough for all of them.
            let mut stage = open(Some(state(&["tasks"])), (width, 3_600.0));
            stage.window.ctx.set_theme(theme);
            stage.setting("Tasks");
            shots.save(&mut stage, &format!("settings-{end}"));
        }
    }
}

fn state(scenes: &[&str]) -> State {
    let mut state = data::busy();
    // The notice alone, without anything that waits.
    if scenes == ["notice"] {
        state = data::empty();
    }
    for scene in scenes {
        assert!(board::play(scene, &mut state.status), "{scene}");
    }
    state
}

fn tasks(shots: &Shots, start: &dyn Fn(&[&str]) -> Stage, end: &str) {
    let mut stage = start(&["tasks"]);
    shots.save(&mut stage, &format!("home-{end}"));
    stage.view("Agents");
    shots.save(&mut stage, &format!("agents-{end}"));
    stage.view("Tasks");
    shots.save(&mut stage, &format!("tasks-{end}"));
    stage.click("New task");
    shots.save(&mut stage, &format!("new-{end}"));
    stage.key(Key::Escape);
    for (key, name) in [("SHOP-9", "task"), ("SHOP-12", "taskasks")] {
        stage.view("Tasks");
        stage.click_on(&format!("{key}, "));
        stage.settle();
        shots.save(&mut stage, &format!("{name}-{end}"));
        // The other one has no more to do than its buttons say.
        if name == "task" {
            stage.click("More");
            shots.save(&mut stage, &format!("taskmore-{end}"));
            stage.key(Key::Escape);
        }
    }
    stage.scroll(4_000.0);
    shots.save(&mut stage, &format!("taskend-{end}"));
    let mut stage = start(&["tasks"]);
    stage.view("Tasks");
    choose(&mut stage, "Which tasks: All open", "To do");
    stage.click_on("SHOP-22, ");
    stage.click("Give to an agent");
    shots.save(&mut stage, &format!("give-{end}"));
    let mut stage = start(&["plane"]);
    stage.view("Tasks");
    shots.save(&mut stage, &format!("noproject-{end}"));
}

fn steps(shots: &Shots, start: &dyn Fn(&[&str]) -> Stage, end: &str) {
    let mut stage = start(&[]);
    stage.open_plane();
    shots.save(&mut stage, &format!("plane1-{end}"));
    stage.key(Key::Enter);
    stage.write("https://plane.example.com/shop");
    shots.save(&mut stage, &format!("plane2-{end}"));
    stage.key(Key::Enter);
    stage.settle();
    shots.save(&mut stage, &format!("plane3-{end}"));
    stage.key(Key::Enter);
    stage.write(board::OWN_KEY);
    shots.save(&mut stage, &format!("plane4-{end}"));
    stage.key(Key::Enter);
    stage.wait_for("The key is that of");
    shots.save(&mut stage, &format!("plane5own-{end}"));
    stage.scroll(4_000.0);
    shots.save(&mut stage, &format!("plane5ownend-{end}"));
}

fn connected(shots: &Shots, start: &dyn Fn(&[&str]) -> Stage, end: &str) {
    let mut stage = start(&["tasks", "plane-broken"]);
    stage.open_plane();
    shots.save(&mut stage, &format!("broken-{end}"));
    let mut stage = start(&["tasks"]);
    stage.open_plane();
    shots.save(&mut stage, &format!("connected-{end}"));
    stage.scroll(4_000.0);
    stage.click("Look what it opens");
    stage.wait_for("It also opens");
    stage.scroll(4_000.0);
    shots.save(&mut stage, &format!("opens-{end}"));
    stage.click("Disconnect");
    shots.save(&mut stage, &format!("disconnect-{end}"));
}

fn versions(shots: &Shots, start: &dyn Fn(&[&str]) -> Stage, end: &str) {
    let mut stage = start(&["tasks", "versions"]);
    shots.save(&mut stage, &format!("versions-{end}"));
    stage.view("Agents");
    shots.save(&mut stage, &format!("versionsbar-{end}"));
    stage.view("Inbox");
    stage.click("Update all to 0.4.1");
    shots.save(&mut stage, &format!("versionsrun-{end}"));
    let mut stage = start(&["versions", "versions-failed"]);
    shots.save(&mut stage, &format!("versionsfail-{end}"));
    let mut stage = start(&["notice"]);
    shots.save(&mut stage, &format!("notice-{end}"));
}
