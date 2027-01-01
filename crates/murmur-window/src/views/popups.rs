//! How this machine's desktop notifies the Human, as part of the settings.

use eframe::egui::Ui;
use murmur_core::Popups;
use murmur_proto::Request;

use crate::{
    action::Action,
    app::App,
    kit::{self, segmented},
    theme,
};

pub fn show(app: &mut App, ui: &mut Ui, current: Popups) {
    let name = format!("Show them on {}", app.this_machine_name());
    // The choices do not fit beside the name on a narrow window.
    let is_small = theme::is_small(ui);
    if is_small {
        kit::text(ui, name.as_str(), theme::medium(theme::BODY), None);
    }
    kit::controls(ui, |ui| {
        if !is_small {
            kit::text(ui, name, theme::medium(theme::BODY), None);
        }
        let options = [
            (Popups::Simple, "Simple"),
            (Popups::Buttons, "With buttons"),
            (Popups::Off, "Off"),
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
