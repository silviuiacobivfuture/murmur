//! The pages of the guide, and the keyboard shortcuts that do something now.

use eframe::egui::{
    Align, Event, Key, Layout, OpenUrl, Rect, Role, ScrollArea, Sense, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, text::LayoutJob,
};

use super::{
    Next,
    help_keys::{KEY_ROW, Keys},
};
use crate::{
    app::{App, View},
    icons,
    keys::{self, Group},
    kit,
    looks::{Kind, Whose},
    theme::{self, Palette},
};

/// From this width on there are two columns.
const TWO: f32 = 712.0;
const BETWEEN: f32 = 32.0;
const LINE: f32 = 30.0;

/// Where the guide is.
const GUIDE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/tree/main/docs/guide");

/// Keys, and what they do.
type Lines = Vec<(Vec<String>, String)>;

pub fn show(app: &mut App, ui: &mut Ui) -> Next {
    let closed = super::title(ui, "Help");
    let letters = app.prefs.has_letters();
    let parts = parts(app, letters);
    let mut sets_up = false;
    let tallest = (ui.ctx().content_rect().height() - 160.0).max(120.0);
    ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
        scroll(ui, tallest);
        let width = ui.available_width();
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        guide(app, ui);
        words(ui);
        colours(ui);
        if width < TWO {
            for (title, lines) in &parts {
                sets_up |= part(ui, title, lines);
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
                        sets_up |= part(ui, title, lines);
                    }
                });
            }
        });
    });
    if sets_up {
        app.open_this_machine();
        return Next::Close;
    }
    if !letters {
        let off = "Keys of one letter are off. Turn them on under Settings, General.";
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

/// The pages of the guide, by what each is about, and the views that they explain.
const PAGES: [(&str, &str, &[View]); 23] = [
    ("start", "Getting started", &[View::Guide]),
    ("flows", "What you can do with murmur", &[View::Home]),
    (
        "tasks",
        "Tasks, goals and checks",
        &[View::Tasks, View::Task],
    ),
    ("plane", "Plane", &[View::Plane]),
    ("work", "How a room works", &[View::Agents, View::Work]),
    (
        "messages",
        "Messages and files",
        &[View::Messages, View::Transfers],
    ),
    ("approvals", "Approvals", &[]),
    ("rooms", "Rooms and other people", &[View::Rooms]),
    (
        "screens",
        "The window, the page and your phone",
        &[View::Settings, View::More, View::Search],
    ),
    ("afar", "Your other machines", &[View::Machines]),
    ("clipboard", "The shared clipboard", &[View::Clipboard]),
    ("security", "Security and the PIN", &[]),
    ("backup", "Backup, restore, and a lost machine", &[]),
    ("trouble", "When something does not work", &[View::Log]),
    ("agents", "Your agents", &[View::Agents]),
    (
        "context",
        "Texts that tell your agents how to work",
        &[View::Text],
    ),
    ("example", "A complete example", &[]),
    ("web", "The page on all your machines", &[]),
    ("login", "Your password, and logging in", &[]),
    ("nets", "Trusted nets", &[]),
    ("sounds", "Sounds", &[]),
    ("ssh", "Your other machines by SSH", &[]),
    ("upkeep", "Updates, storage and removal", &[]),
];

/// The one for the open view comes first.
fn guide(app: &App, ui: &mut Ui) {
    kit::heading(ui, "Read how it works");
    ui.add_space(4.0);
    let (here, others): (Vec<_>, Vec<_>) = PAGES
        .into_iter()
        .partition(|(.., views)| views.contains(&app.view));
    let count = if ui.available_width() < 560.0 { 1 } else { 2 };
    let all: Vec<_> = here.iter().chain(&others).enumerate().collect();
    let each = all.len().div_ceil(count);
    ui.columns(count, |columns| {
        for (index, (file, title, _)) in all {
            let from_left = Layout::top_down(Align::Min);
            columns[index / each].with_layout(from_left, |ui| {
                let url = format!("{GUIDE}/{file}.md");
                let name = match index < here.len() {
                    true => format!("{title}, about this view"),
                    false => (*title).to_owned(),
                };
                let button = kit::Button::new(title).named(&name).tip(&url);
                if ui.add(button).clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(url));
                }
                if index < here.len() {
                    kit::small(ui, "About this view");
                }
            });
        }
    });
    let words = "Without a network, run murmur docs in a terminal.";
    kit::small(ui, words);
    ui.add_space(20.0);
}

fn words(ui: &mut Ui) {
    kit::heading(ui, "What the words mean");
    ui.add_space(6.0);
    for (name, about) in murmur_proto::CONCEPTS {
        kit::text(ui, name, theme::medium(theme::BODY), None);
        // Here it is no command line, so the signs around a command would only confuse.
        kit::small(ui, about.replace('`', ""));
        ui.add_space(8.0);
    }
    ui.add_space(12.0);
}

/// Whose something is, by its colour and sign.
const COLOURS: [(Whose, &str, &str); 5] = [
    (
        Whose::Agent(Kind::Lead, 0),
        "The lead",
        "It always has the crown. The lead of another person has the sign of that person too.",
    ),
    (
        Whose::Agent(Kind::Own, 4),
        "Your agents",
        "All others that belong to you.",
    ),
    (
        Whose::Agent(Kind::Guest, 7),
        "Agents of other people",
        "The name of the person is beside the name of the agent.",
    ),
    (Whose::Me, "You", "Your own messages are at the right."),
    (
        Whose::Shared,
        "A shared room",
        "A room of somebody else that you may use for a time.",
    ),
];

fn colours(ui: &mut Ui) {
    kit::heading(ui, "What the colours mean");
    ui.add_space(6.0);
    for (whose, name, about) in COLOURS {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            kit::who_icon(ui, whose, theme::ICON_LIST);
            ui.vertical(|ui| {
                let color = whose.color(&Palette::of(ui));
                kit::text_in(ui, name, theme::medium(theme::BODY), color);
                kit::small(ui, about);
            });
        });
        ui.add_space(8.0);
    }
    kit::small(
        ui,
        "Each agent has one colour, the same on all screens. The sign says whose it is. With more \
         than 8 agents, some have the same colour.",
    );
    kit::small(ui, "Green, amber and red only say how something is going.");
    ui.add_space(20.0);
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
            let told = keys::all().filter(|key| key.group == group && key.is_told(app));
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
    each.map(|keys| keys.replace("Equal", "=").replace('+', " "))
        .collect()
}

/// How many parts are on the left so that both sides are about as long.
fn split(parts: &[(String, Lines)]) -> usize {
    let tall = |parts: &[(String, Lines)]| -> usize {
        parts.iter().map(|(_, lines)| lines.len().max(1) + 2).sum()
    };
    let longer = |at: &usize| tall(&parts[..*at]).max(tall(&parts[*at..]));
    (1..parts.len()).min_by_key(longer).unwrap_or(1)
}

/// Returns whether the Human wants to set up what is missing.
fn part(ui: &mut Ui, title: &str, lines: &Lines) -> bool {
    let mut sets_up = false;
    kit::heading(ui, title);
    ui.add_space(4.0);
    if lines.is_empty() {
        let missing = "Not set up. You do that on the page of this machine, at Hotkeys.";
        kit::note(ui, missing);
        let open = kit::Button::new("Open this machine").icon(icons::DESKTOP);
        sets_up = ui.add(open).clicked();
    }
    let keys = if theme::is_small(ui) { 120.0 } else { 132.0 };
    for (presses, about) in lines {
        let color = Palette::of(ui).text;
        let whole = ui.available_width();
        let set = Keys::of(ui, presses, keys, whole);
        let width = whole - set.left;
        let font = theme::regular(theme::BODY);
        let mut job = LayoutJob::simple(about.clone(), font, color, width);
        for section in &mut job.sections {
            section.format.line_height = Some(theme::LINE);
        }
        let text = ui.painter().layout_job(job);
        let tall = match set.is_above() {
            true => set.tall + text.size().y + 4.0,
            false => set.tall.max(text.size().y),
        };
        let size = Vec2::new(whole, (tall + 10.0).max(LINE));
        let (place, response) = ui.allocate_exact_size(size, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, about));
        let (mut top, mut below) = (place.center().y - set.tall / 2.0, place.center().y);
        below -= text.size().y / 2.0;
        if set.is_above() {
            top = place.top() + 5.0;
            below = top + set.tall + 4.0;
        }
        let across = Layout::left_to_right(Align::Center);
        for row in presses.chunks(if set.is_stacked {
            1
        } else {
            presses.len().max(1)
        }) {
            let area = Rect::from_min_size(pos2(place.left(), top), Vec2::new(whole, KEY_ROW));
            let mut line = ui.new_child(UiBuilder::new().max_rect(area).layout(across));
            line.spacing_mut().item_spacing.x = theme::GAP;
            for press in row {
                kit::keys(&mut line, press);
            }
            top += KEY_ROW;
        }
        ui.painter()
            .galley(pos2(place.left() + set.left, below), text, color);
    }
    ui.add_space(20.0);
    sets_up
}

/// `ctrl+k` as it is on the keyboard, with a space between two keys.
pub(super) fn label(press: &str) -> String {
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
        "left" => "←".into(),
        "right" => "→".into(),
        "ctrl" if cfg!(target_os = "macos") => "⌘".into(),
        "ctrl" => "Ctrl".into(),
        "alt" => "Alt".into(),
        "shift" => "Shift".into(),
        "enter" => "Enter".into(),
        "escape" => "Esc".into(),
        "menu" => "Menu".into(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_leads_to_the_same_guide_and_every_page_is_there() {
        let page = include_str!("../../../murmur-web/page/seek/guide.js");
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/guide");
        for (file, title, _) in PAGES {
            assert!(page.contains(&format!("['{file}', '{title}'")), "{file}");
            let path = std::path::Path::new(folder).join(format!("{file}.md"));
            assert!(path.exists(), "{file}");
        }
    }
}
