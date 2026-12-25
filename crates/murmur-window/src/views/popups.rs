//! How this machine's desktop notifies the Human, as part of the settings.

use eframe::egui::Ui;
use murmur_core::Popups;
use murmur_proto::Request;

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, segmented},
    theme,
};

pub fn show(app: &mut App, ui: &mut Ui, current: Popups) {
    kit::line(ui, theme::CONTROL, |ui| {
        kit::text(ui, "Show them", theme::medium(theme::BODY), None);
        let options = [
            (Popups::Simple, icons::BELL_RINGING, "Simple"),
            (Popups::Buttons, icons::SHIELD_CHECK, "With buttons"),
            (Popups::Off, icons::PROHIBIT, "Off"),
        ];
        if let Some(popups) = segmented(ui, &options, Some(current))
            && popups != current
            && app.model.is_online()
        {
            app.act(Action::Popups(popups), Request::SetPopups { popups });
        }
    });
    kit::note(ui, current.about());
}
