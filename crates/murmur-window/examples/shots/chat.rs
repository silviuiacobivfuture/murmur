//! A conversation and what one can do in it, named and sized as the pictures of the page.

use eframe::egui::{self, Key};

use super::{
    Shots, open,
    support::{State, chat, stage::Stage},
};

fn talk(stage: &mut Stage) {
    stage.ctrl(Key::N);
    stage.write(chat::WITH);
    stage.key(Key::Enter);
}

pub fn all(shots: &Shots) {
    for (width, height) in [
        (360.0, 760.0),
        (390.0, 844.0),
        (430.0, 932.0),
        (1280.0, 860.0),
    ] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let stage = |state: State, height: f32| {
                let stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("chat-{name}-{width}-{look}"));
            };
            let mut one = stage(chat::chat(), height);
            talk(&mut one);
            save(&mut one, "end");
            one.write("ask @fr");
            save(&mut one, "names");
            one.key(Key::Escape);
            let mut one = stage(chat::chat(), height);
            talk(&mut one);
            one.key(Key::Escape);
            one.key(Key::E);
            save(&mut one, "edit");
            let mut one = stage(chat::chat(), height);
            talk(&mut one);
            one.key(Key::Escape);
            one.key(Key::F);
            one.write("codes");
            one.key(Key::Enter);
            one.key(Key::Enter);
            save(&mut one, "find");
            let mut one = stage(chat::chat(), 2_600.0);
            talk(&mut one);
            save(&mut one, "long");
            let mut one = stage(chat::stopped(), height);
            save(&mut one, "home");
            talk(&mut one);
            save(&mut one, "stopped");
            let mut one = stage(chat::transfers(), height);
            one.view("Transfers");
            save(&mut one, "transfers");
        }
    }
}
