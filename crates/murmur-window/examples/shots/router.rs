//! A message for which murmur finds the agent.

use eframe::egui::{self, Key};

use egui_kittest::kittest::Queryable;

use super::{
    LARGE, SMALL, Shots, open,
    support::{
        State,
        people::shared,
        routing::{found, helpless},
        stage::Stage,
    },
};

const WORDS: &str = "Send me the numbers of May, and say which of them are not sure yet";

pub fn all(shots: &Shots) {
    for (size, look, theme) in [
        (LARGE, "large", egui::Theme::Dark),
        (SMALL, "small", egui::Theme::Dark),
        (LARGE, "light", egui::Theme::Light),
    ] {
        let save = |stage: &mut Stage, name: &str| {
            shots.save(stage, &format!("router-{name}-{look}"));
        };
        let written = |found| {
            let mut state: State = shared();
            state.routing.found = found;
            let mut stage = open(Some(state), size);
            stage.window.ctx.set_theme(theme);
            stage.ctrl(Key::N);
            stage
        };
        let mut stage = written(found(false));
        save(&mut stage, "finder");
        stage.key(Key::Enter);
        save(&mut stage, "empty");
        stage.write(WORDS);
        save(&mut stage, "written");
        stage.key(Key::Enter);
        save(&mut stage, "choose");
        for (found, name) in [
            (helpless(), "helpless"),
            (None, "failed"),
            (found(true), "sent"),
        ] {
            let mut stage = written(found);
            stage.key(Key::Enter);
            stage.write(WORDS);
            stage.key(Key::Enter);
            save(&mut stage, name);
        }
        let mut stage = open(Some(shared()), size);
        stage.window.ctx.set_theme(theme);
        stage.setting("Agents");
        let check = "Always show me who gets a message first";
        stage.window.get_by_label(check).scroll_to_me();
        stage.settle();
        save(&mut stage, "setting");
    }
}
