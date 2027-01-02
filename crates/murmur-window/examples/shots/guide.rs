//! The steps to the first answer, without a room and in a new one.

use eframe::egui;
use egui_kittest::kittest::Queryable;

use super::{
    Shots, open,
    support::{data, guided, stage::Stage},
};

pub fn all(shots: &Shots) {
    for (width, height) in [(390.0, 844.0), (700.0, 800.0), (1280.0, 860.0)] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let stage = |name: &str, has_guide: bool| {
                let mut state = data::empty();
                assert!(guided::play(name, &mut state.status));
                if !has_guide {
                    state.status.guide = None;
                }
                let stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("guide-{name}-{width}-{look}"));
            };
            for name in guided::WITHOUT_ROOM {
                save(&mut stage(name, true), &name.replace(' ', "-"));
            }
            for name in guided::STAGES {
                save(&mut stage(name, true), name);
            }
            // What an older murmur shows.
            save(&mut stage("empty", false), "before");
            for (name, height) in [("empty", 1_900.0), ("machines", 1_900.0)] {
                let mut state = data::empty();
                assert!(guided::play(name, &mut state.status));
                let mut stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage.settle();
                stage.window.get_by_label("Show all steps").click();
                stage.settle();
                save(&mut stage, &format!("all-{name}"));
            }
        }
    }
}
