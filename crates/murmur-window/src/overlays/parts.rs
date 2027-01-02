//! What dialogs have in common.

use std::{fmt::Debug, hash::Hash};

use eframe::egui::{self, Color32, Id, Key, Label, RichText, Role, Stroke, Ui, Vec2, WidgetInfo};
use murmur_proto::Failure;

use super::Next;
use crate::{
    control, icons,
    kit::{self, Row, icon_button},
    text,
    theme::{self, Palette, Tone},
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
    if failure.code == control::NEEDS_LOGIN[0] {
        // No view can forget it, because this is where all of them show an error.
        kit::note(ui, LOG_IN);
        let pressed = kit::small_controls(ui, |ui| {
            ui.add(kit::Button::new("Log in").icon(icons::LOCK_OPEN).primary())
                .clicked()
        });
        if pressed {
            ui.data_mut(|data| data.insert_temp(wants_login(), true));
            ui.ctx().request_repaint();
        }
        return;
    }
    kit::note(ui, format!("Fix: {}", text::clean(&failure.fix)));
    explained(ui, &failure.code);
}

const LOG_IN: &str = "Fix: log in with your murmur password. It is not the PIN of a room.";

fn wants_login() -> egui::Id {
    egui::Id::unique("wants login")
}

/// Whether "Log in" was pressed below an error since this was asked last.
pub(super) fn takes_login(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(wants_login()))
        .is_some()
}

/// The longer entry about an error, which `murmur explain` shows in a terminal. Without an
/// entry there is no button.
pub fn explained(ui: &mut Ui, code: &str) {
    let Some(entry) = murmur_proto::explained(code) else {
        return;
    };
    let id = egui::Id::unique(("explained", code));
    let mut is_open = ui.data(|data| data.get_temp(id)).unwrap_or(false);
    let word = if is_open {
        "Less about this"
    } else {
        "More about this"
    };
    let pressed = kit::small_controls(ui, |ui| {
        ui.add(kit::Button::new(word).icon(icons::CARET_RIGHT).small())
            .clicked()
    });
    if pressed {
        is_open = !is_open;
        ui.data_mut(|data| data.insert_temp(id, is_open));
    }
    if !is_open {
        return;
    }
    kit::note(ui, entry.meaning);
    for (index, step) in entry.steps.iter().enumerate() {
        kit::note(ui, format!("{}. {step}", index + 1));
    }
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

/// One of several ways that are seen at once, with what it means.
pub struct Choice<'a, I> {
    pub id: I,
    pub is_on: bool,
    /// Else `about` says why not.
    pub can: bool,
    pub glyph: &'static str,
    pub title: &'a str,
    pub about: &'a str,
}

/// Returns whether it was chosen now.
pub fn choice(ui: &mut Ui, one: Choice<'_, impl Hash + Debug>) -> bool {
    let row = Row {
        id: Id::unique(one.id),
        height: 52.0,
        selected: one.is_on,
        bleed: kit::PADDING,
        name: &format!("{}, {}", one.title, one.about),
    };
    let pressed = ui.add_enabled_ui(one.can || one.is_on, |ui| {
        plain_row(ui, &row, |ui| {
            let (glyph, tone) = match one.is_on {
                true => (icons::CHECK_CIRCLE, Tone::Accent),
                false => (one.glyph, Tone::Plain),
            };
            kit::icon(ui, glyph, theme::ICON_LIST, tone);
            two_lines(ui, 38.0, |ui| {
                kit::text(ui, one.title, theme::medium(theme::BODY), None);
                let small = theme::regular(theme::SMALL);
                kit::text(ui, one.about, small, Some(Tone::Plain));
            });
        })
    });
    pressed.inner && one.can
}

/// Lines of one row, in the middle of its height.
pub(super) fn two_lines(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui)) {
    let down = eframe::egui::Layout::top_down(eframe::egui::Align::Min);
    ui.with_layout(down, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add_space(((ui.available_height() - height) / 2.0).max(0.0));
        contents(ui);
    });
}

/// A row that is chosen or opened. What is chosen has a sign, not a colour behind it.
pub(super) fn plain_row(ui: &mut Ui, row: &Row<'_>, contents: impl FnOnce(&mut Ui)) -> bool {
    let flat = Row {
        selected: false,
        ..*row
    };
    let response = kit::row(ui, &flat, contents);
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, row.selected, row.name));
    response.clicked()
}

/// What is over the window while a dialog is open.
pub(crate) fn shade(ctx: &egui::Context) -> Color32 {
    match ctx.global_style().visuals.dark_mode {
        true => Color32::from_black_alpha(153),
        false => Color32::from_rgba_unmultiplied(0x14, 0x17, 0x1e, 82),
    }
}

/// A line around a dialog, where it would not be seen without one.
pub(crate) fn edge(ui: &Ui) -> Stroke {
    match crate::herdr::look::is_on(ui) {
        true => Stroke::new(1.0, crate::herdr::look::edge(ui)),
        false => Stroke::NONE,
    }
}
