//! Whether the Human sees who gets a message before murmur sends it, as part of
//! the settings.

use eframe::egui::Ui;
use murmur_proto::{Request, RouteAsk};

use crate::{action::Action, app::App, kit, overlays, router::Routing};

pub fn show(app: &mut App, ui: &mut Ui) {
    let (now, tune) = match app.loaded.router() {
        Some(Ok(now)) => now.clone(),
        Some(Err(failure)) => return overlays::failure_lines(ui, failure),
        None => {
            kit::faint(ui, "Asking");
            return;
        }
    };
    let mut always_ask = now;
    kit::check(
        ui,
        &mut always_ask,
        "Always show me who gets a message first",
    );
    if always_ask != now && app.model.is_online() {
        let request = Request::Route(RouteAsk::Set { always_ask });
        app.act(Action::Router(Routing::AlwaysAsk(always_ask)), request);
    }
    kit::note(
        ui,
        "Off: murmur sends at once when it is sure, and asks when it is not.",
    );
    super::tuning::own_router(app, ui, &tune);
}
