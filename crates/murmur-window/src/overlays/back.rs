//! Gives the keys back to what had them, once a dialog is closed.

use eframe::egui::{self, Id};

use super::draw;
use crate::{
    app::{App, View},
    kit,
};

fn before() -> Id {
    Id::unique("focus before the dialog")
}

/// Keeps in mind where the keys were.
pub fn opens(app: &App, ctx: &egui::Context) {
    let focused = ctx.memory(|memory| memory.focused());
    ctx.data_mut(|data| data.insert_temp(before(), (focused, app.view)));
}

/// Shows the dialog. Once it is closed, the keys go on where they were before it.
pub fn show(app: &mut App, ctx: &egui::Context) {
    if super::parts::takes_login(ctx) {
        if app.overlay.is_none() {
            opens(app, ctx);
        }
        super::login::hold(&mut app.overlay, None, "");
        ctx.request_repaint();
    }
    draw(app, ctx);
    let was: Option<(Option<Id>, View)> = ctx.data(|data| data.get_temp(before()));
    let Some((was, view)) = was.filter(|_| app.overlay.is_none()) else {
        return;
    };
    if ctx.memory(|memory| memory.top_modal_layer().is_some()) {
        // What is below takes no keys until the dialog is gone for a whole frame.
        ctx.request_repaint();
        return;
    }
    ctx.data_mut(|data| data.remove::<(Option<Id>, View)>(before()));
    let now = ctx.memory(|memory| memory.focused());
    let is_there = |id: &Id| ctx.read_response(*id).is_some();
    // Something else may have been given the focus since.
    if let Some(id) = was.filter(is_there)
        && now.is_none_or(|now| !is_there(&now))
        && app.view == view
    {
        kit::marks::mark(ctx, id);
    }
}
