//! What something means, for the pointer and for the keyboard alike.

use eframe::egui::{Context, Event, Id, Popup, Response, Tooltip, Ui};

use crate::theme;

/// Shows a text while the pointer is on something, or while the keyboard is.
pub fn tip(response: Response, text: &str) -> Response {
    let ctx = response.ctx.clone();
    let is_marked = response.has_focus() && !response.hovered();
    if is_marked && is_by_key(&ctx) && !Popup::is_any_open(&ctx) {
        let (layer, id) = (response.layer_id, response.id.with("tip"));
        Tooltip::always_open(ctx, layer, id, &response).show(|ui| {
            ui.set_max_width(ui.spacing().tooltip_width);
            words(ui, text);
        });
        return response;
    }
    response.on_hover_ui(|ui| words(ui, text))
}

fn words(ui: &mut Ui, text: &str) {
    let (size, color) = (theme::BODY, ui.visuals().text_color());
    ui.label(super::marked::colored(ui, text, (size, color), None));
}

/// Whether the Human used the keyboard last, and not the pointer.
fn is_by_key(ctx: &Context) -> bool {
    let used = ctx.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            Event::Key { pressed: true, .. } => Some(true),
            Event::PointerButton { pressed: true, .. } | Event::Touch { .. } => Some(false),
            _ => None,
        })
    });
    let id = Id::unique("by key");
    ctx.data_mut(|data| {
        if let Some(used) = used {
            data.insert_temp(id, used);
        }
        data.get_temp(id).unwrap_or_default()
    })
}
