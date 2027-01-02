//! What dialogs have in common.

use eframe::egui::{self, Key, Label, RichText, Ui, Vec2};
use murmur_proto::Failure;

use super::Next;
use crate::{
    icons,
    kit::{self, icon_button},
    text,
    theme::{self, Palette},
};

/// Holding the key that opened a dialog chooses nothing in it.
pub fn is_entered(input: &egui::InputState) -> bool {
    input.events.iter().any(|event| {
        let egui::Event::Key {
            key,
            pressed,
            repeat,
            ..
        } = event
        else {
            return false;
        };
        *key == Key::Enter && *pressed && !*repeat
    })
}

/// The title of a dialog. Returns true if its close button was pressed.
pub fn title(ui: &mut Ui, title: &str) -> bool {
    let size = theme::control(ui);
    ui.horizontal_top(|ui| {
        let width = ui.available_width() - size - 8.0;
        let down = egui::Layout::top_down(egui::Align::Min);
        let words = ui.allocate_ui_with_layout(Vec2::new(width, size), down, |ui| {
            let font = theme::bold(theme::PAGE);
            // Its first line is beside the button.
            let line = ui.fonts_mut(|fonts| fonts.row_height(&font));
            ui.add_space((size - line) / 2.0);
            let words = RichText::new(title).font(font);
            ui.add(Label::new(words).wrap()).rect.width()
        });
        ui.add_space(width - words.inner);
        icon_button(ui, icons::X, "Close (Escape)").clicked()
    })
    .inner
}

/// Why the last attempt failed.
pub fn failure_lines(ui: &mut Ui, failure: &Failure) {
    let line = format!("{} [{}]", text::clean(&failure.message), failure.code);
    let color = Palette::of(ui).bad;
    let line = RichText::new(line).font(theme::medium(theme::BODY));
    ui.add(Label::new(line.color(color)).wrap());
    kit::note(ui, format!("Why: {}", text::clean(&failure.why)));
    kit::note(ui, format!("Fix: {}", text::clean(&failure.fix)));
}

/// The end of a dialog: whether the button was pressed, or Cancel.
pub(super) fn buttons(ui: &mut Ui, label: &str, blocked: Option<&str>) -> (bool, Next) {
    ui.add_space(4.0);
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let button = kit::Button::new(label).primary().blocked(blocked);
            let pressed = ui.add(button).clicked();
            let next = match ui.add(kit::Button::new("Cancel")).clicked() {
                true => Next::Close,
                false => Next::Stay,
            };
            (pressed, next)
        })
    })
}
