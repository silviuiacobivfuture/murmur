//! Whether the Human sees who gets a message before murmur sends it, as part of
//! the settings.

use eframe::egui::Ui;
use murmur_proto::{Request, RouteAsk, RouterState};

use super::router_talk;
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Button},
    overlays,
    router::Routing,
};

/// The agent that finds who gets a message, and can ask back.
fn switch(app: &mut App, ui: &mut Ui) {
    let info = app.router_info();
    let is_on = info.is_on();
    let mut on = is_on;
    kit::check(ui, &mut on, "Let a router find who gets my messages");
    if on != is_on && app.model.is_online() {
        app.turn_router(on);
    }
    let words = match info.words.as_str() {
        "" => router_talk::ABOUT,
        words => words,
    };
    kit::note(ui, words);
    if is_on {
        kit::controls(ui, |ui| {
            let chat = Button::new("Open its chat").icon(icons::TREE_STRUCTURE);
            if ui.add(chat).clicked() {
                app.go(View::Router);
            }
            let again = Button::new("Start it again").icon(icons::ARROWS_CLOCKWISE);
            if info.state == RouterState::Away
                && ui.add(again.blocked(app.model.blocked())).clicked()
            {
                app.turn_router(true);
            }
        });
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    switch(app, ui);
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
        "On: you see each address first, and the router gets none of these messages. Off: the \
         router gets them if it runs. If none runs, murmur sends at once when it is sure, and \
         asks when it is not.",
    );
    super::tuning::own_router(app, ui, &tune);
}
