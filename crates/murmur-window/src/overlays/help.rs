//! The list of keyboard shortcuts that do something now.

use eframe::egui::{
    Align, Event, Key, Layout, Role, ScrollArea, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2,
    text::LayoutJob,
};

use super::Next;
use crate::{
    app::App,
    keys::{Group, KEYS},
    kit,
    theme::{self, Palette},
};

/// From this width on there are two columns.
const TWO: f32 = 712.0;
const BETWEEN: f32 = 32.0;
const LINE: f32 = 30.0;

/// Keys, and what they do.
type Lines = Vec<(Vec<String>, String)>;

pub fn show(app: &App, ui: &mut Ui) -> Next {
    let closed = super::title(ui, "Keyboard shortcuts");
    let letters = app.prefs.has_letters();
    let parts = parts(app, letters);
    let tallest = (ui.ctx().content_rect().height() - 160.0).max(120.0);
    ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
        scroll(ui, tallest);
        let width = ui.available_width();
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        if width < TWO {
            for (title, lines) in &parts {
                part(ui, title, lines);
            }
            return;
        }
        let half = (width - BETWEEN) / 2.0;
        let (left, right) = parts.split_at(split(&parts));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = BETWEEN;
            for side in [left, right] {
                let down = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(Vec2::new(half, 0.0), down, |ui| {
                    ui.set_width(half);
                    ui.spacing_mut().item_spacing = Vec2::new(theme::GAP, 0.0);
                    for (title, lines) in side {
                        part(ui, title, lines);
                    }
                });
            }
        });
    });
    if !letters {
        let off = "Keys of one letter are off. Turn them on under Settings, This window.";
        kit::note(ui, off);
    }
    let again = ui.input(|input| {
        let mut events = input.events.iter();
        events.any(|event| matches!(event, Event::Text(text) if text == "?"))
    });
    if closed || again {
        Next::Close
    } else {
        Next::Stay
    }
}

fn parts(app: &App, letters: bool) -> Vec<(String, Lines)> {
    let here = format!("Here, in {}", app.view.name());
    let groups = [
        (Group::Here, here),
        (Group::Everywhere, "Everywhere".into()),
        (Group::Writing, "While you write".into()),
    ];
    let mut parts: Vec<_> = groups
        .into_iter()
        .map(|(group, title)| {
            let told = KEYS.iter();
            let told = told.filter(|key| key.group == group && key.is_told(app));
            let lines = told.map(|key| {
                let presses = key.shown(letters).map(label).collect();
                (presses, key.about.to_owned())
            });
            (title, lines.collect::<Lines>())
        })
        .collect();
    let hotkeys = app.options.hotkeys.iter();
    let hotkeys = hotkeys.map(|(keys, what)| (presses(keys), (*what).to_owned()));
    parts.push(("Anywhere on this machine".into(), hotkeys.collect()));
    parts
}

/// A key can have two combinations, each on a line of its own.
fn presses(keys: &str) -> Vec<String> {
    let each = keys.split(" or ");
    each.map(|keys| keys.replace('+', " ")).collect()
}

/// How many parts are on the left so that both sides are about as long.
fn split(parts: &[(String, Lines)]) -> usize {
    let tall = |parts: &[(String, Lines)]| -> usize {
        parts.iter().map(|(_, lines)| lines.len().max(1) + 2).sum()
    };
    let longer = |at: &usize| tall(&parts[..*at]).max(tall(&parts[*at..]));
    (1..parts.len()).min_by_key(longer).unwrap_or(1)
}

fn part(ui: &mut Ui, title: &str, lines: &Lines) {
    kit::heading(ui, title);
    ui.add_space(4.0);
    if lines.is_empty() {
        let missing = "Not set up. Run `murmur hotkeys install` in a terminal.";
        kit::note(ui, missing);
    }
    let keys = if theme::is_small(ui) { 120.0 } else { 132.0 };
    for (index, (presses, about)) in lines.iter().enumerate() {
        let color = Palette::of(ui).text;
        let mut job = LayoutJob::simple(
            about.clone(),
            theme::regular(theme::BODY),
            color,
            ui.available_width() - keys - theme::GAP,
        );
        for section in &mut job.sections {
            section.format.line_height = Some(theme::LINE);
        }
        let text = ui.painter().layout_job(job);
        let tall = (text.size().y + 10.0).max(LINE);
        let size = Vec2::new(ui.available_width(), tall);
        let (place, response) = ui.allocate_exact_size(size, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, about));
        if index > 0 {
            let line = (1.0, Palette::of(ui).line);
            ui.painter().hline(place.x_range(), place.top(), line);
        }
        let across = Layout::left_to_right(Align::Center);
        let mut line = ui.new_child(UiBuilder::new().max_rect(place).layout(across));
        line.spacing_mut().item_spacing.x = theme::GAP;
        for press in presses {
            kit::keys(&mut line, press);
        }
        // What has many keys begins later.
        let left = line.cursor().left().max(place.left() + keys + theme::GAP);
        let top = place.center().y - text.size().y / 2.0;
        ui.painter().galley(pos2(left, top), text, color);
    }
    ui.add_space(20.0);
}

/// `ctrl+k` as it is on the keyboard, with a space between two keys.
fn label(press: &str) -> String {
    let mut words = Vec::new();
    let mut rest = press;
    // `ctrl++` is Ctrl with +.
    while let Some(at) = rest.find('+').filter(|at| *at > 0 && at + 1 < rest.len()) {
        words.push(named(&rest[..at]));
        rest = &rest[at + 1..];
    }
    words.push(named(rest));
    words.join(" ")
}

fn named(key: &str) -> String {
    match key {
        "down" => "↓".into(),
        "up" => "↑".into(),
        "ctrl" if cfg!(target_os = "macos") => "⌘".into(),
        "ctrl" => "Ctrl".into(),
        "alt" => "Alt".into(),
        "shift" => "Shift".into(),
        "enter" => "Enter".into(),
        "escape" => "Esc".into(),
        "pagedown" => "Page\u{a0}Down".into(),
        "pageup" => "Page\u{a0}Up".into(),
        other => other.to_uppercase(),
    }
}

/// The dialog has nothing to choose, so the keys of lists move it.
fn scroll(ui: &mut Ui, page: f32) {
    let by = ui.input(|input| {
        let pressed = |key| input.key_pressed(key);
        let line = 2.0 * LINE;
        let down = pressed(Key::J) || pressed(Key::ArrowDown);
        let up = pressed(Key::K) || pressed(Key::ArrowUp);
        let far = page - LINE;
        f32::from(u8::from(up)) * line - f32::from(u8::from(down)) * line
            + f32::from(u8::from(pressed(Key::PageUp))) * far
            - f32::from(u8::from(pressed(Key::PageDown))) * far
    });
    if by != 0.0 {
        ui.scroll_with_delta(Vec2::new(0.0, by));
    }
}
