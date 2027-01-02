//! The line of a pane to write to its agent. It has the same drafts and sends in
//! the same way as the composer of the other layout.

use eframe::egui::{
    Align, Frame, Id, Key, KeyboardShortcut, Layout, Margin, Modifiers, Rect, RichText, Role,
    ScrollArea, TextEdit, Ui, UiBuilder, WidgetInfo, vec2,
};
use murmur_core::{Address, Recipient};

use super::{
    look::{self, LINE},
    parts::{bit, write},
    tree::Id as PaneId,
};
use crate::{
    app::App,
    icons, kit,
    overlays::{Overlay, files::FilePicker},
    theme::{self, Palette},
    views::{commands, composer, composer_head, talk::Draft},
};

pub fn id(pane: PaneId) -> Id {
    Id::unique(("herdr prompt", pane))
}

/// Returns how high it wants to be.
///
/// `tall` is the height of the pane, of which the text takes a third at most.
pub fn show(
    app: &mut App,
    ui: &mut Ui,
    area: Rect,
    who: &Address,
    (pane, tall): (PaneId, f32),
) -> f32 {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let with = Recipient::Agent(who.clone());
    let id = id(pane);
    let is_typed_in = ui.memory(|memory| memory.has_focus(id));
    let is_open = app.overlay.is_none();
    let mut draft = app.talk.drafts.remove(&with).unwrap_or_default();
    let seat = composer::command_seat(app, &with, &draft);
    if let Some(seat) = seat.filter(|_| is_typed_in && is_open)
        && let Some(cursor) = commands::keys(app, ui, &seat, &mut draft.text)
    {
        composer::place_cursor(ui, id, cursor);
    }
    // `consume_key` alone would also take Shift+Enter.
    let mut send = is_typed_in
        && is_open
        && ui.input_mut(|i| i.modifiers.is_none() && i.consume_key(Modifiers::NONE, Key::Enter));
    let is_focused = app.tab().focus == pane;
    if is_focused && is_open && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
        app.overlay = Some(Overlay::Files(FilePicker::attach(with.clone(), ui.ctx())));
    }
    // While it is being sent, the text cannot have the focus.
    if is_focused && is_open && !draft.sending && std::mem::take(&mut app.talk.focus) {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    let edge = if is_typed_in { p.soft } else { p.border };
    for line in [
        area.with_max_y(area.top() + 1.0),
        area.with_min_y(area.bottom() - 1.0),
    ] {
        ui.painter().rect_filled(line, 0.0, edge);
    }
    // A finger needs more room.
    let least = theme::pressable(ui, 30.0);
    let margin = (least - LINE) / 2.0;
    let inside = area.shrink2(vec2(ch, margin));
    let sign = inside.with_max_y(inside.top() + LINE);
    let color = if is_typed_in { p.accent } else { p.faint };
    write(
        ui,
        sign.with_max_x(sign.left() + 2.0 * ch),
        &[bit("❯", color)],
    );
    let text = inside.with_min_x(inside.left() + 2.0 * ch);
    // It would otherwise be cut at the height of the last frame.
    let text = text.with_max_y(text.top() + 4000.0);
    let mut inner = ui.new_child(UiBuilder::new().id_salt("prompt").max_rect(text));
    inner.set_clip_rect(area.shrink(1.0).intersect(ui.clip_rect()));
    let ui = &mut inner;
    ui.spacing_mut().item_spacing = vec2(ch, 4.0);
    let is_begun = !draft.is_unused();
    ui.scope(|ui| composer_head::replying(app, ui, &mut draft));
    let stops_edit = ui.scope(|ui| composer_head::editing(ui, &draft)).inner;
    if let Some(cursor) = ui
        .scope(|ui| composer::commands(app, ui, &with, &mut draft))
        .inner
    {
        composer::place_cursor(ui, id, cursor);
    }
    let tallest = (tall / 3.0).max(LINE);
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        ui.set_max_height(tallest);
        ui.spacing_mut().item_spacing.x = 0.0;
        send |= buttons(app, ui, &with, &draft, is_begun);
        let width = ui.available_width();
        ui.allocate_ui_with_layout(vec2(width, LINE), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            write_in(app, ui, &mut draft, (id, who, tallest));
        });
    });
    if is_begun {
        composer::files(app, ui, &mut draft, &with);
        ui.spacing_mut().icon_spacing = ch;
        if draft.edit.is_none() {
            composer::permission(ui, &mut draft.ask_each);
        }
        let (line, tone) = composer::explain(app, &with, &draft.text);
        kit::text(ui, line, theme::regular(theme::SMALL), Some(tone));
    }
    let height = ui.min_rect().height() + 2.0 * margin;
    composer::deliver(app, &with, draft, send && !stops_edit);
    if stops_edit {
        app.talk.stop_edit(&with);
    }
    height.max(least)
}

fn write_in(app: &App, ui: &mut Ui, draft: &mut Draft, (id, who, tallest): (Id, &Address, f32)) {
    const BEFORE: &str = "Write to ";
    let named = app.model.named(who);
    let hint = format!("{BEFORE}{}", named.words());
    let letters = (ui.available_width() / look::ch(ui)) as usize;
    let short = format!(
        "{BEFORE}{}",
        named.within(letters.saturating_sub(BEFORE.len()))
    );
    let faint = Palette::of(ui).faint;
    ScrollArea::vertical()
        .id_salt(id)
        .max_height(tallest)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let newline = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
            let edit = TextEdit::multiline(&mut draft.text)
                .id(id)
                .frame(Frame::NONE)
                .margin(Margin::symmetric(0, 1))
                .hint_text(RichText::new(short).color(faint))
                .desired_width(f32::INFINITY)
                .desired_rows(1)
                .return_key(newline)
                .interactive(!draft.sending);
            let response = ui.add(edit);
            response.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, &hint));
        });
}

/// At the right of the text. Returns whether to send.
fn buttons(app: &mut App, ui: &mut Ui, with: &Recipient, draft: &Draft, is_begun: bool) -> bool {
    let p = Palette::of(ui);
    let mut send = false;
    if is_begun {
        let blocked = composer::cannot_send(app, with, draft);
        let label = if draft.sending { "Sending" } else { "Send" };
        send = key(
            ui,
            icons::PAPER_PLANE_RIGHT,
            label,
            label,
            (p.accent, blocked),
        );
    }
    if key(ui, icons::PAPERCLIP, "", "Attach", (p.faint, None)) {
        app.overlay = Some(Overlay::Files(FilePicker::attach(with.clone(), ui.ctx())));
    }
    send
}

/// An icon and a word on the line of the text.
fn key(
    ui: &mut Ui,
    glyph: &str,
    word: &str,
    name: &str,
    (color, blocked): (eframe::egui::Color32, Option<&str>),
) -> bool {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let letters = word.chars().count() as f32;
    let width = theme::ICON
        + 2.0 * ch
        + if word.is_empty() {
            0.0
        } else {
            (letters + 1.0) * ch
        };
    let (_, place) = ui.allocate_space(vec2(width, LINE));
    // On a small window it is easier to press than it looks.
    let grip = place.expand2(vec2(0.0, (theme::pressable(ui, LINE) - LINE) / 2.0));
    let id = ui.scope_id().with(name);
    let response = ui.interact(grip, id, eframe::egui::Sense::click());
    let can = blocked.is_none();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, can, name));
    let color = match (can, response.hovered()) {
        (false, _) => p.faint,
        (true, true) => p.text,
        (true, false) => color,
    };
    let icon = Rect::from_min_size(place.min + vec2(ch, 0.0), vec2(theme::ICON, LINE));
    ui.painter().text(
        icon.center(),
        eframe::egui::Align2::CENTER_CENTER,
        glyph,
        theme::icon(theme::ICON),
        color,
    );
    let text = place.with_min_x(icon.right() + ch);
    write(ui, text, &[bit(word, color).bold()]);
    kit::focus_ring(ui, &response, 0);
    let is_pressed = response.clicked() && can;
    if let Some(blocked) = blocked {
        kit::tip(response, blocked);
    } else if word.is_empty() {
        kit::tip(response, name);
    }
    is_pressed
}
