//! Each tab of the settings, at two widths.

use eframe::egui;

use super::{Shots, open, support::people};

const TABS: [&str; 6] = [
    "General",
    "Notifications",
    "Access",
    "Agents",
    "Tasks",
    "This machine",
];

pub fn all(shots: &Shots) {
    for (size, look, theme) in [
        ((360.0, 1_200.0), "light", egui::Theme::Light),
        ((1280.0, 1_000.0), "dark", egui::Theme::Dark),
    ] {
        let mut stage = open(Some(people::shared()), size);
        stage.window.ctx.set_theme(theme);
        for tab in TABS {
            stage.setting(tab);
            shots.save(&mut stage, &format!("settings-{tab}-{}-{look}", size.0));
        }
        stage.setting("General");
        stage.click("Find a setting");
        stage.write("machine");
        shots.save(&mut stage, &format!("settings-found-{}-{look}", size.0));
    }
}
