//! The list of keyboard shortcuts.

use eframe::egui::{
    self, CornerRadius, Grid, ScrollArea, Sense, Ui, Vec2, WidgetInfo, accesskit::Role,
};

use super::Next;
use crate::{
    kit,
    theme::{self, Palette},
};

/// A title, and keys with what they do.
type Group = (&'static str, &'static [(&'static str, &'static str)]);

const KEYS: f32 = 150.0;

const GROUPS: [Group; 4] = [
    (
        "In this window",
        &[
            ("Ctrl+1 to Ctrl+5", "Open a view"),
            ("Ctrl+Tab", "Next view, with Shift the previous one"),
            ("Ctrl+K", "Go to a view, agent or team"),
            ("Ctrl+N", "New message"),
            ("Ctrl+F", "Search in this view"),
            ("Tab, arrow keys", "Move between controls"),
            ("Enter or Space", "Use the marked control"),
            ("Ctrl+D", "Dismiss the shown problem"),
            ("Ctrl+R", "Reconnect now"),
            ("Ctrl+L", "Lock or unlock, if a PIN is set"),
            ("Ctrl+Plus, Ctrl+Minus", "Larger or smaller"),
            ("F1 or ?", "This list"),
            ("Escape", "Close a dialog or the window"),
        ],
    ),
    (
        "Messages",
        &[
            ("Alt+Up, Alt+Down", "Previous or next conversation"),
            ("Enter", "Send"),
            ("Shift+Enter", "New line"),
            ("Ctrl+O", "Attach files"),
        ],
    ),
    (
        "Clipboard",
        &[("Up, Down", "Choose an item"), ("Ctrl+C", "Copy it")],
    ),
    (
        "Home",
        &[
            ("A", "Allow the first message that waits"),
            ("D", "Deny it"),
        ],
    ),
];

pub fn show(ui: &mut Ui, hotkeys: &[(String, &str)]) -> Next {
    let closed = super::title(ui, "Keyboard shortcuts");
    let tallest = (ui.ctx().content_rect().height() - 140.0).max(120.0);
    ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
        ui.set_width(ui.available_width());
        outside(ui, hotkeys);
        let (general, others) = GROUPS.split_at(1);
        if ui.available_width() >= 760.0 {
            ui.columns(2, |sides| {
                groups(&mut sides[0], general);
                groups(&mut sides[1], others);
            });
        } else {
            groups(ui, &GROUPS);
        }
    });
    if closed { Next::Close } else { Next::Stay }
}

/// The hotkeys that need no window, apart from the keys used inside it.
fn outside(ui: &mut Ui, hotkeys: &[(String, &str)]) {
    const TITLE: &str = "Anywhere on this machine";
    if hotkeys.is_empty() {
        kit::heading(ui, TITLE);
        let missing = "Not set up. Run `murmur hotkeys install` in a terminal.";
        kit::text(ui, missing, theme::regular(theme::BODY), None);
        ui.add_space(8.0);
    } else {
        let keys: Vec<_> = hotkeys
            .iter()
            .map(|(keys, what)| (keys.as_str(), *what))
            .collect();
        list(ui, TITLE, &keys);
    }
}

fn groups(ui: &mut Ui, groups: &[Group]) {
    for (title, keys) in groups {
        list(ui, title, keys);
    }
}

fn list(ui: &mut Ui, title: &str, keys: &[(&str, &str)]) {
    kit::heading(ui, title);
    Grid::new(title)
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for (key, action) in keys {
                ui.allocate_ui(Vec2::new(KEYS, 24.0), |ui| {
                    ui.set_width(KEYS);
                    keycap(ui, key);
                });
                kit::text(ui, *action, theme::regular(theme::BODY), None);
                ui.end_row();
            }
        });
    ui.add_space(8.0);
}

fn keycap(ui: &mut Ui, key: &str) {
    let p = Palette::of(ui);
    let galley = ui
        .painter()
        .layout_no_wrap(key.into(), theme::medium(theme::SMALL), p.text);
    let size = Vec2::new(galley.size().x + 14.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    // Painted text is not read out by itself.
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, key));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(5), p.raised);
    let place = egui::pos2(rect.left() + 7.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(place, galley, p.text);
}
