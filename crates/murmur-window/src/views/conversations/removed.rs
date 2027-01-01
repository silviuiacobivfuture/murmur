//! Those of whom only messages are left: one line that opens and closes their list, and
//! below it a small line for each.

use eframe::egui::{Id, Response, Ui, UiBuilder, accesskit};
use murmur_core::Recipient;

use super::entry;
use crate::{
    app::App,
    icons,
    kit::{self, Fact, Row, row},
    moving, text,
    theme::{self, Palette, Tone},
};

pub const SWITCH: f32 = 40.0;
pub const HEIGHT: f32 = 30.0;
/// They begin where the name of the line above them does.
const INDENT: f32 = 32.0;
const ICON: f32 = 14.0;

/// Returns whether it was pressed.
pub fn switch(app: &App, ui: &mut Ui, count: usize) -> bool {
    let title = format!("Removed agents ({count})");
    let is_open = app.talk.with_removed;
    let selected = app.talk.selected.as_ref();
    let line = Row {
        id: Id::unique("removed agents"),
        height: theme::pressable(ui, SWITCH),
        // The one that is open is in it, and not seen.
        selected: !is_open && selected.is_some_and(|with| app.model.is_removed(with)),
        bleed: 0.0,
        name: &title,
    };
    let response = row(ui, &line, |ui| {
        let arrow = match is_open {
            true => icons::CARET_DOWN,
            false => icons::CARET_RIGHT,
        };
        kit::icon(ui, arrow, theme::ICON_LIST, Tone::Plain);
        let font = theme::medium(theme::BODY);
        kit::text(ui, &title, font, Some(Tone::Plain));
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_expanded(is_open);
        node.add_action(accesskit::Action::Click);
    });
    let tip = match is_open {
        true => "Hide them",
        false => "Their messages are still here",
    };
    response.on_hover_text(tip).clicked()
}

pub fn show(app: &App, ui: &mut Ui, with: &Recipient) -> Response {
    let title = app.model.title_of(with);
    let name = format!("{title}, {with}");
    let selected = app.talk.selected.as_ref() == Some(with);
    let last = app.model.sorted.thread(with).and_then(|t| t.entries.last());
    let line = Row {
        id: Id::unique(("conversation", with)),
        height: theme::pressable(ui, HEIGHT),
        selected,
        bleed: 0.0,
        name: &name,
    };
    let mut place = ui.available_rect_before_wrap();
    place.min.x += INDENT;
    place.set_height(line.height);
    let inside = ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
        row(ui, &line, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let p = Palette::of(ui);
            let (color, font) = match selected {
                true => (p.text, theme::medium(theme::SMALL)),
                false => (p.soft, theme::regular(theme::SMALL)),
            };
            let glyph = match with {
                Recipient::Agent(_) => icons::ROBOT,
                Recipient::Group(_) => icons::USERS_THREE,
            };
            kit::icon_in(ui, glyph, ICON, color);
            kit::right(ui, |ui| {
                if let Some(entry) = last {
                    let time = entry.item.timestamp.millis;
                    // The day is enough, and leaves the room to the names.
                    let when = text::when(time, text::now());
                    kit::faint(ui, when.split(',').next().unwrap_or_default());
                }
                let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                ui.with_layout(across, |ui| {
                    let machine = match with {
                        Recipient::Agent(who) => vec![entry::machine(app, who)],
                        Recipient::Group(_) => Vec::<Fact>::new(),
                    };
                    // Both stay, and the longer one is cut first.
                    let whole = ui.available_width();
                    let beside = kit::facts_width(ui, &machine).min(whole * 0.5);
                    ui.scope(|ui| {
                        ui.set_max_width((whole - beside - 8.0).max(0.0));
                        kit::text_in(ui, &title, font, color);
                    });
                    if !machine.is_empty() {
                        kit::facts(ui, &machine, 1);
                    }
                });
            });
        })
    });
    let response = inside.inner;
    moving::chat_shown(ui, response.rect, with);
    response.on_hover_text(format!("{name}\nRemoved from this room"))
}
