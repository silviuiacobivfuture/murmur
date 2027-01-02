//! The way of work of a project, its checks and its goals, for a comparison with the
//! page. `SIZES` and `THEMES` in the environment choose which.

use eframe::egui::{self, Key};

use super::super::{
    Shots, Stage, open,
    support::{State, board, data, look::choose},
};

fn list(name: &str, all: &str) -> Vec<String> {
    let chosen = std::env::var(name).unwrap_or_else(|_| all.into());
    chosen.split(',').map(str::to_owned).collect()
}

fn state(scenes: &[&str]) -> State {
    let mut state = data::busy();
    for scene in scenes {
        assert!(board::play(scene, &mut state.status), "{scene}");
    }
    state
}

pub fn all(shots: &Shots) {
    for width in list("SIZES", "360,390,430,1280") {
        let width: f32 = width.parse().expect("a width");
        let height = if width < 700.0 { 844.0 } else { 860.0 };
        for look in list("THEMES", "dark,light") {
            let end = format!("{width}-{look}");
            let start = |scenes: &[&str]| {
                let mut stage = open(Some(state(scenes)), (width, height));
                stage.window.ctx.set_theme(match look.as_str() {
                    "light" => egui::Theme::Light,
                    _ => egui::Theme::Dark,
                });
                stage.view("Tasks");
                stage.settle();
                stage
            };
            projects(shots, &start, &end, width < 700.0);
            one_task(shots, &start, &end);
            let mut stage = start(&["way", "plane-broken"]);
            shots.save(&mut stage, &format!("broken-{end}"));
            let mut stage = start(&["way-quiet"]);
            shots.save(&mut stage, &format!("quietall-{end}"));
            tab(&mut stage, width < 700.0, "SHOP");
            shots.save(&mut stage, &format!("quiet-{end}"));
        }
    }
}

/// The tab of a project has its name where there is room.
fn tab(stage: &mut Stage, is_small: bool, key: &str) {
    let name = stage.daemon.as_ref().and_then(|daemon| {
        let state = daemon.state.lock().ok()?;
        let mut all = state.status.settings.projects.iter();
        all.find(|one| one.key == key).map(|one| one.name.clone())
    });
    let name = name.filter(|_| !is_small).unwrap_or_else(|| key.into());
    stage.click(&name);
    stage.settle();
}

fn projects(shots: &Shots, start: &dyn Fn(&[&str]) -> Stage, end: &str, is_small: bool) {
    let mut stage = start(&["way"]);
    shots.save(&mut stage, &format!("all-{end}"));
    tab(&mut stage, is_small, "SHOP");
    for part in ["way", "way2", "way3", "way4"] {
        shots.save(&mut stage, &format!("{part}-{end}"));
        stage.scroll(700.0);
    }
    stage.click("Tasks");
    shots.save(&mut stage, &format!("list-{end}"));
    stage.click("Checks");
    shots.save(&mut stage, &format!("checks-{end}"));
    stage.scroll(4_000.0);
    shots.save(&mut stage, &format!("checks2-{end}"));
    stage.scroll(-4_000.0);
    stage.click_on("Light. ");
    shots.save(&mut stage, &format!("looser-{end}"));
    stage.key(Key::Escape);
    for (key, name) in [("WEB", "web"), ("LAB", "free")] {
        tab(&mut stage, is_small, key);
        shots.save(&mut stage, &format!("{name}-{end}"));
    }
}

fn one_task(shots: &Shots, start: &dyn Fn(&[&str]) -> Stage, end: &str) {
    for (key, name) in [
        ("SHOP-9", "task"),
        ("SHOP-43", "risky"),
        ("SHOP-45", "asked"),
        ("SHOP-40", "goal"),
        ("SHOP-14", "round"),
    ] {
        let mut stage = start(&["way"]);
        // High enough to press each of them.
        let size = stage.window.ctx.content_rect().size();
        stage.window.set_size(egui::vec2(size.x, 3_000.0));
        stage.settle();
        stage.click_on(&format!("{key}, SHOP"));
        stage.window.set_size(size);
        stage.settle();
        shots.save(&mut stage, &format!("{name}-{end}"));
        stage.scroll(4_000.0);
        shots.save(&mut stage, &format!("{name}2-{end}"));
        if name == "round" {
            stage.click("More");
            shots.save(&mut stage, &format!("more-{end}"));
            stage.click("Change the text");
            shots.save(&mut stage, &format!("edit-{end}"));
            stage.key(Key::Escape);
            stage.settle();
            stage.click("More");
            stage.click("Goal, order, priority, time and risk");
            shots.save(&mut stage, &format!("plan-{end}"));
        }
    }
    let mut stage = start(&["way"]);
    stage.ctrl(Key::K);
    stage.write("page");
    shots.save(&mut stage, &format!("find-{end}"));
    stage.click_on("Look for ");
    std::thread::sleep(std::time::Duration::from_millis(300));
    stage.wait_for("Messages and texts");
    shots.save(&mut stage, &format!("seek-{end}"));
    stage.click("What was decided");
    stage.wait_for("Show: All");
    shots.save(&mut stage, &format!("past-{end}"));
    stage.view("Tasks");
    stage.key(Key::F1);
    shots.save(&mut stage, &format!("help-{end}"));
    stage.key(Key::Escape);
    choose(&mut stage, "Which tasks: All open", "To do");
    stage.click("New task");
    shots.save(&mut stage, &format!("new-{end}"));
}
