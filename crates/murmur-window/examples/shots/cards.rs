//! The cards for dialogs, takeovers and the orchestrator, named and sized as
//! the pictures of the page, for a comparison with it.

use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable;
use murmur_proto::{Closed, Role};

use super::{
    Shots, open,
    support::{State, cards, stage::Stage},
};

const LIST: Key = Key::Num1;
const OTHER: Key = Key::Num2;
const SETTINGS: Key = Key::Num5;

struct Series<'a> {
    shots: &'a Shots,
    width: f32,
    look: &'static str,
}

impl Series<'_> {
    fn stage(&self, state: State, height: f32, view: Key) -> Stage {
        let mut stage = open(Some(state), (self.width, height));
        let theme = match self.look {
            "dark" => egui::Theme::Dark,
            _ => egui::Theme::Light,
        };
        stage.window.ctx.set_theme(theme);
        stage.ctrl(view);
        stage
    }

    fn save(&self, stage: &mut Stage, name: &str) {
        let name = format!("{name}-{}-{}", self.width, self.look);
        self.shots.save(stage, &name);
    }

    fn one(&self, state: State, height: f32, view: Key, name: &str) {
        self.save(&mut self.stage(state, height, view), name);
    }
}

pub fn all(shots: &Shots) {
    for width in [390.0, 1280.0] {
        for look in ["dark", "light"] {
            let series = Series { shots, width, look };
            dialogs(&series);
            takeovers(&series);
            orchestrator(&series);
            settings(&series);
        }
    }
}

fn dialogs(series: &Series) {
    let tall = 1_900.0;
    let mut stage = series.stage(cards::with(vec![cards::questions()]), tall, LIST);
    series.save(&mut stage, "questions");
    let several = "With an account they already have at a very large company whose name does \
                   not fit on one line of a phone";
    for name in ["PostgreSQL", "Add a note"] {
        stage.click(name);
    }
    stage.write(&"Only if the backup keeps working. ".repeat(6));
    stage.click("With a link by e-mail");
    stage.click(several);
    stage
        .window
        .get_all_by_label("Another answer")
        .nth(1)
        .unwrap()
        .click();
    stage.settle();
    stage.write("With a passkey");
    series.save(&mut stage, "questions-half");
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| cards::close(state, Closed::Terminal));
    series.save(&mut stage, "answered-elsewhere");
    let command = cards::permission(502, cards::COMMAND, false);
    series.one(cards::with(vec![command]), 800.0, LIST, "permission");
    let trick = vec![cards::trick()];
    series.one(cards::with(trick.clone()), 1_300.0, LIST, "permission-cut");
    series.one(cards::with(trick), 800.0, OTHER, "bar-permission");
    let state = cards::with(vec![cards::questions()]);
    series.one(state, 800.0, OTHER, "bar-questions");
}

fn takeovers(series: &Series) {
    let main = cards::takeover(Role::Main);
    let state = cards::moving(vec![main.clone()]);
    series.one(state, 844.0, LIST, "takeover-main");
    let mut home = cards::takeover(Role::Home);
    home.receiver_accepted = true;
    let state = cards::moving(vec![home]);
    series.one(state, 844.0, LIST, "takeover-other-accepted");
    let mut stage = series.stage(cards::moving(vec![main.clone()]), 844.0, OTHER);
    // A small window has only a line for it, which is pressed as a whole.
    match stage.shows("Look at it") {
        true => stage.click("Look at it"),
        false => stage.click_on("Make laptop"),
    }
    series.save(&mut stage, "takeover-overlay");
    stage.click("Accept for desk");
    series.save(&mut stage, "takeover-one-side");
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.role_requests[0].receiver_accepted = true);
    series.save(&mut stage, "takeover-moving");
    let mut state = cards::moving(vec![main]);
    state.status.dialogs = vec![cards::trick()];
    series.one(state, 844.0, OTHER, "bar-both");
}

fn orchestrator(series: &Series) {
    let failed = || cards::away(false, Some(cards::not_logged_in()));
    let mut stage = series.stage(cards::away(true, None), 1_100.0, LIST);
    series.save(&mut stage, "orchestrator-away");
    stage.click("Folder: An empty one");
    series.save(&mut stage, "orchestrator-folder");
    series.one(failed(), 1_100.0, LIST, "orchestrator-failed");
    let mut state = cards::away(false, None);
    cards::forbid(&mut state.status);
    series.one(state, 1_100.0, LIST, "orchestrator-not-allowed");
    series.one(failed(), 844.0, OTHER, "bar-orchestrator");
}

fn settings(series: &Series) {
    let mut state = cards::away(false, None);
    cards::replace(&mut state.status);
    let mut stage = series.stage(state, 1_300.0, LIST);
    stage.click("Wait for it");
    stage.ctrl(SETTINGS);
    let last = stage.window.get_by_label("Start a new one");
    last.scroll_to_me();
    series.save(&mut stage, "settings-waiting");
    let mut stage = series.stage(cards::quiet(), 1_300.0, SETTINGS);
    stage.window.get_by_label("Set a PIN").scroll_to_me();
    series.save(&mut stage, "settings");
}
