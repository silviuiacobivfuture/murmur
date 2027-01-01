//! The sounds in the settings, at the widths of the page.

use eframe::egui;
use egui_kittest::kittest::Queryable;
use murmur_proto::{QuietHours, SoundChange};

use super::{Shots, open, support::people};

pub fn all(shots: &Shots) {
    for (width, look, theme) in [
        (360.0, "light", egui::Theme::Light),
        (390.0, "dark", egui::Theme::Dark),
        (430.0, "light", egui::Theme::Light),
        (1280.0, "light", egui::Theme::Light),
        (1280.0, "dark", egui::Theme::Dark),
    ] {
        for name in ["on", "off", "paused", "quiet", "deaf"] {
            let mut state = people::shared();
            let sounds = &mut state.starting.sounds;
            let until = murmur_proto::tomorrow(super::support::data::now(), 13 * 60);
            let hours = QuietHours {
                from: 22 * 60,
                to: 7 * 60,
            };
            match name {
                "off" => sounds.settings.change(SoundChange::On { on: false }),
                "paused" => sounds.settings.change(SoundChange::Pause { until }),
                "quiet" => sounds
                    .settings
                    .change(SoundChange::Quiet { hours: Some(hours) }),
                "deaf" => sounds.deaf = true,
                _ => {}
            }
            let mut stage = open(Some(state), (width, 1_500.0));
            stage.window.ctx.set_theme(theme);
            stage.setting("Notifications");
            stage.wait_for("On all your machines");
            stage.window.get_by_label("Sounds").scroll_to_me();
            stage.settle();
            shots.save(&mut stage, &format!("sounds-{name}-{width}-{look}"));
        }
    }
}
