//! Whether agents may read the log of murmur, as part of the settings.

use eframe::egui::Ui;
use murmur_proto::{LOG_AGENTS, LogAsk, Request};

use crate::{
    action::Action,
    app::App,
    kit::{self, segmented},
    theme,
};

pub fn show(app: &mut App, ui: &mut Ui, current: bool) {
    kit::controls(ui, |ui| {
        let name = "Agents may read the log";
        kit::text(ui, name, theme::medium(theme::BODY), None);
        let options = [(true, "On"), (false, "Off")];
        if let Some(allowed) = segmented(ui, &options, Some(current))
            && allowed != current
            && app.model.is_online()
        {
            let request = Request::Log(LogAsk::SetAgents { allowed });
            app.act(Action::AgentsReadLog(allowed), request);
        }
    });
    kit::note(ui, LOG_AGENTS);
}
