//! Every screen and every dialog, as the tests measure them. `ONLY`, `SIZES` and
//! `THEMES` in the environment choose some of them.

use eframe::egui;

use super::{Shots, open, support::tour};

fn is_left_out(name: &str, word: &str) -> bool {
    let chosen = std::env::var(name);
    chosen.is_ok_and(|all| !all.split(',').any(|one| one == word))
}

pub fn all(shots: &Shots) {
    for (width, height) in tour::SIZES {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            if is_left_out("SIZES", &width.to_string()) || is_left_out("THEMES", look) {
                continue;
            }
            for stop in tour::VIEWS.iter().chain(tour::OVERLAYS) {
                if is_left_out("ONLY", stop.name) {
                    continue;
                }
                let mut stage = open(Some((stop.state)()), (width, height));
                stage.window.ctx.set_theme(theme);
                (stop.open)(&mut stage);
                shots.save(&mut stage, &format!("{}-{width}-{look}", stop.name));
            }
        }
    }
}
