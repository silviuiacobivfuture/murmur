//! The bars around the panes: what waits elsewhere, the keys of a mode, and what
//! was done.

use std::time::Duration;

use eframe::egui::{
    self, Id, Rect, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, vec2,
};

use super::{
    Mode,
    look::{self, LINE},
    parts::{bit, say, write},
    states::State,
};
use crate::{app::App, kit::Button, shell::SHOWN_DONE, text, theme::Palette, views::waiting_line};

/// What waits and has no pane is listed up to here.
const MOST_STRAYS: usize = 3;

/// What waits and has no pane that could show it.
pub fn strays(app: &mut App, ui: &mut Ui) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    for entry in app.strays().iter().take(MOST_STRAYS) {
        let title = waiting_line::title(app, entry);
        let size = vec2(ui.available_width(), crate::theme::pressable(ui, 30.0));
        let (_, area) = ui.allocate_space(size);
        let stroke = Stroke::new(1.0, p.bad);
        ui.painter()
            .rect_stroke(area, 0.0, stroke, StrokeKind::Inside);
        let look_at = "Look at it";
        let width = look_at.len() as f32 * ch + 20.0;
        let (text, button) = area.split_left_right_at_x(area.right() - width);
        let sign = State::Blocked.sign(app.herdr.spaces.marks);
        let bits = [bit(format!("{sign} "), p.bad), bit(&title, p.text)];
        say(ui, text.shrink2(vec2(ch, 0.0)), &bits);
        let builder = UiBuilder::new()
            .id_salt(("stray", crate::inbox::key_of(entry)))
            .max_rect(button.shrink(2.0));
        let mut ui = ui.new_child(builder);
        if ui.add(Button::new(look_at).small()).clicked() {
            app.open_entry(entry);
        }
    }
}

/// Says which keys count now. Returns how high it is.
pub fn mode_bar(app: &App, ui: &mut Ui, place: Rect) -> f32 {
    let (name, keys) = match app.herdr.mode {
        Mode::Usual => return 0.0,
        Mode::Prefix => (
            " PREFIX ",
            "esc cancel, w workspace nav, g goto, v split right, - split down, ? keybinds",
        ),
        Mode::Navigate => (
            " NAVIGATE ",
            "esc back, ↑/↓ workspace, enter open, tab pane, ? keybinds",
        ),
        Mode::Resize => (" RESIZE ", "h/l width, j/k height, esc done"),
        Mode::Copy => (
            " COPY ",
            "j/k line, ctrl+d/u page, g/G start and end, esc done",
        ),
    };
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let wide = |text: &str| text.chars().count() as f32 * ch;
    let mut at = vec2(wide(name) + 2.0 * ch, 0.0);
    let mut words = Vec::new();
    for text in keys.split(", ") {
        let width = wide(text);
        if at.x + width > place.width() && at.x > 0.0 {
            at = vec2(0.0, at.y + LINE);
        }
        words.push((at, text));
        at.x += width + 2.0 * ch;
    }
    let height = at.y + LINE;
    let bar = place.with_min_y(place.bottom() - height);
    let response = ui.interact(bar, Id::unique("herdr mode"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Status, true, format!("{name}{keys}")));
    ui.painter().rect_filled(bar, 0.0, p.raised);
    let chip = Rect::from_min_size(bar.min, vec2(wide(name), LINE));
    let (fill, color) = match app.herdr.mode {
        Mode::Resize => (look::extra(ui).purple, p.page),
        _ => (p.accent, p.on_accent),
    };
    ui.painter().rect_filled(chip, 0.0, fill);
    write(ui, chip.expand2(vec2(1.0, 0.0)), &[bit(name, color).bold()]);
    for (at, text) in words {
        let (key, rest) = text.split_once(' ').unwrap_or((text, ""));
        let line = Rect::from_min_max(
            bar.min + at,
            egui::pos2(bar.right(), bar.top() + at.y + LINE),
        );
        write(
            ui,
            line,
            &[bit(key, p.accent), bit(format!(" {rest}"), p.text)],
        );
    }
    height
}

/// Says for a moment what happened.
pub fn toast(app: &App, ui: &Ui, all: Rect) {
    let Some(done) = &app.notices.done else {
        return;
    };
    let left = SHOWN_DONE.saturating_sub(text::now().saturating_sub(done.at));
    if left == 0 {
        return;
    }
    ui.ctx()
        .request_repaint_after(Duration::from_millis(left + 20));
    egui::Area::new(Id::unique("herdr toast"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(all.max - vec2(12.0, 32.0))
        .interactable(false)
        .show(ui.ctx(), |ui| {
            let p = Palette::of(ui);
            egui::Frame::new()
                .fill(p.page)
                .stroke(Stroke::new(1.0, p.accent))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.set_max_width(all.width() - 52.0);
                    let mut job = egui::text::LayoutJob::default();
                    let format = |color| egui::TextFormat::simple(look::regular(), color);
                    job.append("● ", 0.0, format(look::extra(ui).teal));
                    job.append(&done.text, 0.0, format(p.text));
                    ui.add(egui::Label::new(job).wrap());
                });
        });
}
