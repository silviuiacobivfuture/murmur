//! The experimental way of sending, as part of the settings.

use eframe::egui::Ui;
use murmur_proto::Request;

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, segmented},
    theme,
};

pub fn show(app: &mut App, ui: &mut Ui, current: bool) {
    kit::line(ui, theme::CONTROL, |ui| {
        let name = "Faster sending on poor connections";
        kit::text(ui, name, theme::medium(theme::BODY), None);
        let options = [
            (false, icons::PROHIBIT, "Standard"),
            (true, icons::ARROW_UP, "Faster"),
        ];
        if let Some(enabled) = segmented(ui, &options, Some(current))
            && enabled != current
            && app.model.is_online()
        {
            let request = Request::SetFastSending { enabled };
            app.act(Action::FastSending(enabled), request);
        }
    });
    kit::note(ui, murmur_proto::FAST_SENDING);
}
