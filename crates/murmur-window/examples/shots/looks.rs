//! Whose something is, in every place that says it.

use eframe::egui::{self, Key};

use super::{
    Shots, chats, open,
    support::{State, stage::Stage, whose},
};

const SIZES: [(f32, f32); 2] = [(360.0, 780.0), (1280.0, 860.0)];

pub fn all(shots: &Shots) {
    for size in SIZES {
        for (theme, look) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            let stage = |state: State| {
                let stage = open(Some(state), size);
                stage.window.ctx.set_theme(theme);
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("{name}-{}-{look}", size.0));
            };
            let mut one = stage(whose::room());
            one.view("Chats");
            save(&mut one, "1-list");
            chats::right_click(&mut one, "Code reviewer, reviewer@desk");
            save(&mut one, "2-menu");
            one.key(Key::Escape);
            one.reach("Code reviewer, reviewer@desk");
            save(&mut one, "3-lead");
            one.key(Key::R);
            one.write(" @");
            save(&mut one, "4-reply");
            let mut one = stage(whose::room());
            one.view("Chats");
            one.reach("Frontend: settings page, frontend@laptop, of bob");
            save(&mut one, "5-guest");
            let mut one = stage(whose::room());
            one.view("Chats");
            one.reach("Whole room: home, @all");
            save(&mut one, "6-all");
            let mut one = stage(whose::room());
            one.view("Inbox");
            save(&mut one, "7-inbox");
            one.view("Agents");
            save(&mut one, "8-map");
            one.key(Key::F1);
            one.scroll(if size.0 < 600.0 { 700.0 } else { 260.0 });
            save(&mut one, "9-help");
            let mut one = stage(whose::room());
            one.open_work("reviewer@desk");
            one.click("With others");
            save(&mut one, "10-work");
        }
    }
}
