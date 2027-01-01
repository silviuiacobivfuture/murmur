//! The line above what waits: the choice of what is shown, and the way from one card to
//! the next.

use eframe::egui::{Align, Color32, Context, Layout, Ui};
use murmur_proto::InboxItem;

use super::{
    FIRST_CARDS, Home,
    sections::{self, Part, Section, machine_of},
};
use crate::{
    app::App,
    inbox::key_of,
    keys,
    kit::{self, Button, Select, marks, segmented},
    theme,
};

const ONLY: &str = "There is no other one";
/// Between the choices.
const GAP: f32 = 24.0;
const GAP_SMALL: f32 = 8.0;
/// What a menu takes beside its word.
const CARET: f32 = 24.0;

/// A choice, how it is called, and how much there is of it.
type Counted<T> = (Option<T>, String);

/// How many there would be of each, with the other two choices as they are.
fn counted<T: Clone + PartialEq>(
    home: &Home,
    all: &[InboxItem],
    part: Part,
    current: Option<&T>,
    options: Vec<(T, String)>,
    is_of: impl Fn(&InboxItem, &T) -> bool,
) -> Vec<Counted<T>> {
    let near = all
        .iter()
        .filter(|entry| home.sieve.fits(entry, Some(part)));
    let near: Vec<_> = near.collect();
    let mut shown = vec![(None, format!("All {}", near.len()))];
    for (value, name) in options {
        let count = near.iter().filter(|entry| is_of(entry, &value)).count();
        if count > 0 || current == Some(&value) {
            shown.push((Some(value), format!("{name} {count}")));
        }
    }
    shown
}

/// Returns what was chosen in a menu.
fn menu<T: Clone + PartialEq>(
    ui: &mut Ui,
    (id, name, all): (&str, &str, Option<&str>),
    options: Vec<Counted<T>>,
    current: Option<&T>,
) -> Option<Option<T>> {
    let place = options.iter().position(|(one, _)| one.as_ref() == current);
    let words = options.iter().map(|(value, word)| match (value, all) {
        // The word alone would not say what all of it are.
        (None, Some(all)) => format!("{all}: {}", word.to_lowercase()),
        _ => word.clone(),
    });
    let words: Vec<_> = words.map(|word| (word, String::new())).collect();
    let select = Select {
        id,
        name,
        word: &words[place.unwrap_or(0)].0,
        blocked: None,
    };
    // A menu is not cut, it goes to the next line.
    let font = theme::medium(theme::BODY);
    let word = ui
        .painter()
        .layout_no_wrap(select.word.into(), font, Color32::PLACEHOLDER);
    if ui.available_size_before_wrap().x < word.size().x + CARET {
        ui.end_row();
    }
    let chosen = select.show(ui, &words, place)?;
    options.into_iter().nth(chosen).map(|(value, _)| value)
}

/// Shows it only where there is something to choose from.
pub fn line(app: &mut App, ui: &mut Ui, all: &[InboxItem], left: &[InboxItem]) {
    if all.len() < 2 {
        return;
    }
    let is_small = theme::is_small(ui);
    let top = ui.cursor().min;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing =
            eframe::egui::vec2(if is_small { GAP_SMALL } else { GAP }, 0.0);
        sieve(app, ui, all);
        if !is_small && left.len() > 1 {
            pager(app, ui, left);
        }
    });
    if is_small && left.len() > 1 {
        turning(app, ui, left);
    }
    // There the line stays where it is while the cards turn.
    if app.home.is_turned && is_small {
        let line = eframe::egui::Rect::from_min_size(top, eframe::egui::vec2(1.0, 44.0));
        ui.scroll_to_rect(line, Some(Align::TOP));
    }
    app.home.is_turned = false;
}

fn sieve(app: &mut App, ui: &mut Ui, all: &[InboxItem]) {
    let home = &app.home;
    let sieve = &home.sieve;
    let sections = Section::ALL.map(|one| (one, one.about().word.to_owned()));
    let sections = counted(
        home,
        all,
        Part::Section,
        sieve.section.as_ref(),
        sections.into(),
        |entry, one| Section::of(entry) == *one,
    );
    let mut next = sieve.clone();
    if theme::is_small(ui) {
        let about = ("sieve group", "What is shown", None);
        if let Some(one) = menu(ui, about, sections, sieve.section.as_ref()) {
            next.section = one;
        }
    } else {
        let words: Vec<_> = sections
            .iter()
            .map(|(one, word)| (*one, word.as_str()))
            .collect();
        if let Some(one) = segmented(ui, &words, Some(sieve.section)) {
            next.section = one;
        }
    }
    let mut rooms: Vec<(String, String)> = Vec::new();
    let mut machines: Vec<(String, String)> = Vec::new();
    for entry in all {
        if !rooms.iter().any(|(id, _)| *id == entry.room) {
            rooms.push((entry.room.clone(), entry.room_name.to_string()));
        }
        if let Some(name) = machine_of(entry)
            && !machines.iter().any(|(known, _)| known == name)
        {
            machines.push((name.to_owned(), name.to_owned()));
        }
    }
    machines.sort();
    if rooms.len() > 1 {
        let current = sieve.room.as_ref();
        let options = counted(home, all, Part::Room, current, rooms, |entry, one| {
            entry.room == *one
        });
        let about = ("sieve room", "Of which room", Some("Rooms"));
        if let Some(one) = menu(ui, about, options, current) {
            next.room = one;
        }
    }
    if machines.len() > 1 {
        let current = sieve.machine.as_ref();
        let options = counted(home, all, Part::Machine, current, machines, |entry, one| {
            machine_of(entry) == Some(one.as_str())
        });
        let about = ("sieve machine", "On which machine", Some("Machines"));
        if let Some(one) = menu(ui, about, options, current) {
            next.machine = one;
        }
    }
    if next != app.home.sieve {
        app.home.sieve = next;
        app.home.at = None;
        ui.ctx().request_repaint();
    }
}

/// At the right, where many cards are one below the other.
fn pager(app: &mut App, ui: &mut Ui, left: &[InboxItem]) {
    /// What both words take.
    const WIDTH: f32 = 150.0;
    if ui.available_size_before_wrap().x < WIDTH {
        ui.end_row();
    }
    let space = ui.available_size_before_wrap().x;
    let size = eframe::egui::vec2(space, theme::control(ui));
    let to_left = Layout::right_to_left(Align::Center);
    ui.allocate_ui_with_layout(size, to_left, |ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        for (by, name, key) in [(1, "Next", "J"), (-1, "Previous", "K")] {
            let tip = format!("{name} ({key})");
            if ui.add(Button::new(name).small().tip(&tip)).clicked() {
                go(app, ui.ctx(), left, by);
            }
        }
    });
}

/// Where one card fills the window, with its place among the others.
fn turning(app: &mut App, ui: &mut Ui, left: &[InboxItem]) {
    let place = app.home.place_in(left);
    let count = app.inbox.at_least(left.len());
    let mut by = None;
    kit::controls(ui, |ui| {
        let blocked = |is_end: bool| is_end.then_some(ONLY);
        let before = Button::new("Previous").blocked(blocked(place == 0));
        if ui.add(before).clicked() {
            by = Some(-1);
        }
        kit::right(ui, |ui| {
            let next = Button::new("Next").blocked(blocked(place + 1 >= left.len()));
            if ui.add(next).clicked() {
                by = Some(1);
            }
            let middle = Layout::centered_and_justified(eframe::egui::Direction::LeftToRight);
            ui.with_layout(middle, |ui| {
                let words = format!("{} of {count}", place + 1);
                kit::text(ui, words, theme::medium(theme::BODY), None);
            });
        });
    });
    if let Some(by) = by {
        go(app, ui.ctx(), left, by);
    }
}

/// Goes to the next card, or to the one before. Returns whether there is one.
fn go(app: &mut App, ctx: &Context, left: &[InboxItem], by: isize) -> bool {
    let is_small = theme::small(ctx);
    let from = match is_small {
        true => Some(app.home.place_in(left)),
        false => marks::marked(ctx).and_then(|mark| {
            let is_it = |entry: &InboxItem| keys::card_id(&key_of(entry)) == mark.id;
            left.iter().position(is_it)
        }),
    };
    let next = match from {
        Some(from) => from.checked_add_signed(by),
        None if by > 0 => Some(0),
        None => left.len().checked_sub(1),
    };
    let Some((next, entry)) = next.and_then(|next| Some((next, left.get(next)?))) else {
        return false;
    };
    let key = key_of(entry);
    app.home.at = Some(key.clone());
    app.home.reach = Some(key);
    app.home.is_turned = true;
    if !is_small {
        app.home.cards = app.home.cards.max((next + 1).saturating_sub(FIRST_CARDS));
    }
    app.asked.rest();
    ctx.request_repaint();
    true
}

/// For the keys, where one card fills the window.
pub fn step(app: &mut App, ctx: &Context, by: isize) -> bool {
    let all = sections::all(app);
    let left = app.home.sieve.sift(&all);
    go(app, ctx, &left, by)
}

/// A finger that goes to the side over a card, and not up or down, turns it.
pub fn swipe(app: &mut App, ui: &Ui, cards: eframe::egui::Rect, left: &[InboxItem]) {
    use eframe::egui::{Event, TouchPhase};
    let events = ui.input(|input| input.raw.events.clone());
    for event in events {
        let Event::Touch { phase, pos, .. } = event else {
            continue;
        };
        match phase {
            TouchPhase::Start => {
                let is_card = cards.intersect(ui.clip_rect()).contains(pos);
                app.home.swipe = is_card.then_some(pos);
            }
            TouchPhase::End => {
                let Some(start) = app.home.swipe.take() else {
                    continue;
                };
                let by = pos - start;
                if by.x.abs() > 60.0 && by.y.abs() < 40.0 {
                    go(app, ui.ctx(), left, if by.x < 0.0 { 1 } else { -1 });
                }
            }
            TouchPhase::Cancel => app.home.swipe = None,
            TouchPhase::Move => {}
        }
    }
}
