//! What a scan found in one folder: its parts as a picture and as a list, and what is
//! not in them.

use eframe::egui::{Align, CornerRadius, Id, Layout, Sense, Ui, vec2};
use murmur_proto::{Found, Group, Measure, Part};

use super::{
    blocks::{picture, tone},
    disk::{Wish, files},
    title,
};
use crate::{
    icons,
    kit::{self, Button, Row},
    text,
    theme::{self, Palette, Tone},
    views::machines,
};

const LISTED: usize = 30;

pub(super) fn can_open(part: &Part) -> bool {
    !part.is_file && !part.unreadable && (part.more || !part.parts.is_empty())
}

pub(super) fn below(under: &[String], name: &str) -> Wish {
    Wish::Open(under.iter().cloned().chain([name.to_owned()]).collect())
}

pub(super) fn show(
    ui: &mut Ui,
    found: &Found,
    (under, shows_all): (&[String], bool),
    blocked: Option<&str>,
) -> Option<Wish> {
    let mut wish = way(ui, found, under, blocked);
    let all = found.part.size;
    let mut parts: Vec<_> = found.part.parts.iter().collect();
    parts.sort_by_key(|part| std::cmp::Reverse(part.size));
    kit::line(ui, 24.0, |ui| {
        kit::text(ui, text::size(all), theme::bold(theme::HEADING), None);
        let when = text::when(found.at, text::now());
        let length = match found.measure {
            Measure::Length => ", by length and not by room on the disk",
            _ => "",
        };
        let words = format!("{}, scanned {when}{length}", files(found.part.files));
        kit::faint(ui, words);
    });
    if parts.is_empty() {
        kit::note(ui, "Nothing in here is large enough to be shown.");
    }
    if parts.len() > 1 && !theme::is_small(ui) {
        wish = picture(ui, &parts, all, under).or(wish);
    }
    let listed = if shows_all { parts.len() } else { LISTED };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, part) in parts.iter().take(listed).enumerate() {
            if line(ui, part, index, all) {
                wish = Some(below(under, &part.name));
            }
        }
    });
    let smaller = all.saturating_sub(parts.iter().map(|part| part.size).sum());
    if !parts.is_empty() && smaller > all / 1000 {
        kit::line(ui, 20.0, |ui| {
            let small = || theme::regular(theme::SMALL);
            kit::right(ui, |ui| {
                kit::text(ui, text::size(smaller), small(), Some(Tone::Plain));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let words = "Smaller things, not listed";
                    kit::text(ui, words, small(), Some(Tone::Plain));
                });
            });
        });
    }
    if parts.len() > listed {
        let words = format!("Show all {}", parts.len());
        if ui.add(Button::new(&words)).clicked() {
            wish = Some(Wish::All);
        }
    }
    if under.is_empty() {
        honest(ui, found);
        groups(ui, &found.groups);
    }
    wish
}

/// "/ › home › ann", each of which leads back there.
fn way(ui: &mut Ui, found: &Found, under: &[String], blocked: Option<&str>) -> Option<Wish> {
    let mut wish = None;
    ui.horizontal_wrapped(|ui| {
        ui.set_min_height(theme::control(ui));
        let steps = std::iter::once(&found.place).chain(under);
        for (index, name) in steps.enumerate() {
            let name = text::one_line(name, 40);
            if index == under.len() {
                let name = match index {
                    0 => format!("What is on {name}"),
                    _ => name,
                };
                kit::text(ui, name, theme::medium(theme::BODY), None);
                continue;
            }
            let label = format!("Back to {name}");
            let back = Button::new(&name).named(&label).blocked(blocked);
            if ui.push_id(index, |ui| ui.add(back)).inner.clicked() {
                wish = Some(Wish::Open(under[..index].to_vec()));
            }
            kit::icon(ui, icons::CARET_RIGHT, theme::ICON_SMALL, Tone::Plain);
        }
    });
    wish
}

/// What was not found or read, so that the numbers add up.
fn honest(ui: &mut Ui, found: &Found) {
    let all = found.part.size;
    if let Some(rest) = found.rest(all).filter(|rest| *rest > all / 100) {
        kit::note(
            ui,
            format!(
                "{} more is used on this disk. The scan did not find what that is: files that \
                 murmur may not read, snapshots, or what the file system needs for itself.",
                text::size(rest)
            ),
        );
    }
    if found.unreadable > 0 {
        let count = text::plural(found.unreadable, "folder", "folders");
        let some = found.unreadable_places.iter().take(3);
        let some: Vec<_> = some.map(|place| text::one_line(place, 60)).collect();
        let such = match some.is_empty() {
            true => String::new(),
            false => format!(", such as {}", some.join(", ")),
        };
        let words = format!("Not readable: {count}{such}. What is in there is not counted.");
        kit::note(ui, words);
    }
}

/// What can often go, by its kind. murmur only names it.
fn groups(ui: &mut Ui, groups: &[Group]) {
    if groups.is_empty() {
        return;
    }
    ui.add_space(8.0);
    title(ui, "By kind");
    let mut groups: Vec<_> = groups.iter().collect();
    groups.sort_by_key(|group| std::cmp::Reverse(group.size));
    for group in groups {
        kit::line(ui, 42.0, |ui| {
            kit::right(ui, |ui| {
                title(ui, &text::size(group.size));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        title(ui, group.kind.words());
                        let largest = group.largest.first();
                        let largest = largest.map(|(place, _)| text::one_line(place, 100));
                        let largest = largest.map(|place| format!("largest {place}"));
                        let count = text::plural(group.count, "place", "places");
                        let words: Vec<_> = [count].into_iter().chain(largest).collect();
                        let small = theme::regular(theme::SMALL);
                        kit::text(ui, words.join(", "), small, Some(Tone::Plain));
                    });
                });
            });
        });
    }
    let words =
        "murmur deletes nothing here. An agent on this machine can help you, if you ask it.";
    kit::note(ui, words);
}

fn line(ui: &mut Ui, part: &Part, index: usize, all: u64) -> bool {
    let name = text::one_line(&part.name, 120);
    let state = match part {
        part if part.unreadable => "Not readable".into(),
        part if part.is_file => "File".into(),
        part => files(part.files),
    };
    let kind = part.kind.map(|kind| kind.words().to_owned());
    let about: Vec<_> = kind.into_iter().chain([state]).collect();
    let about = about.join(" · ");
    let size = text::size(part.size);
    let share = part.size as f64 / all.max(1) as f64;
    let opens = can_open(part);
    let inside = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let p = Palette::of(ui);
        let (mark, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
        let round = CornerRadius::same(4);
        ui.painter().rect_filled(mark, round, tone(&p, index));
        kit::right(ui, |ui| {
            match opens {
                true => kit::leads(ui),
                false => ui.add_space(theme::ICON + ui.spacing().item_spacing.x),
            }
            let end = Layout::top_down(Align::Max);
            ui.allocate_ui_with_layout(vec2(72.0, 38.0), end, |ui| {
                ui.set_width(72.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                title(ui, &size);
                let words = match share < 0.01 {
                    true => "under 1 %".into(),
                    false => format!("{:.0} %", share * 100.0),
                };
                let small = theme::regular(theme::SMALL);
                kit::text(ui, words, small, Some(Tone::Plain));
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(5.0);
                    title(ui, &name);
                    let small = theme::regular(theme::SMALL);
                    kit::text(ui, &about, small, Some(Tone::Plain));
                    ui.add_space(5.0);
                    let (at, width) = (ui.cursor().min, ui.available_width());
                    machines::bar(ui, at, width, (share as f32, p.accent));
                    ui.add_space(5.0);
                });
            });
        });
    };
    if !opens {
        ui.push_id(index, |ui| {
            kit::indented(ui, 0.0, |ui| kit::line(ui, 60.0, inside));
        });
        return false;
    }
    let row = Row {
        id: Id::unique(("disk part", index, &part.name)),
        height: 60.0,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("Open {name}, {size}, {about}"),
    };
    kit::row(ui, &row, inside).clicked()
}
