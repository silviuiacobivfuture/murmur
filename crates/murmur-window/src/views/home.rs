//! The first screen: what waits for the Human in all rooms, the map of who is there,
//! and where to go on. Nothing here changes the room that is shown, except going
//! to a place in another one.

use std::collections::HashSet;

use eframe::egui::{Align, Layout, Role, Sense, Ui, Vec2, WidgetInfo};
use murmur_core::{Address, Recipient};
use murmur_proto::{Event, InboxItem, Item, Leading, Waiting};

use super::{
    approvals, changes, dialogs, guide, home_rows, lead, map, needs_look, offer, overview, places,
    questions, task_card, tasks, texts, updates,
};
use crate::{
    app::{App, View},
    icons,
    inbox::{Key, answerer, key_of},
    keys,
    kit::{self, Button},
    people,
    place::Spot,
    text,
    theme::{self, Actor, Palette, Tone},
    threads, top,
};

/// From this width on there are two columns.
const BESIDE: f32 = 900.0;
/// The width of the second one, and the space between them.
const ASIDE: std::ops::RangeInclusive<f32> = 300.0..=400.0;
const BETWEEN: f32 = 32.0;
/// Cards and answers that are shown at first. On a small window the rooms
/// would otherwise be far below.
const FIRST_CARDS: usize = 5;
const FIRST_CARDS_SMALL: usize = 3;
const FIRST_ANSWERS: usize = 3;
const MORE: usize = 10;

/// What the Human wants to see more of.
#[derive(Default)]
pub struct Home {
    cards: usize,
    answers: usize,
    pub map: map::Map,
    /// Messages that are shown in full.
    pub whole: HashSet<Key>,
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let open = app.inbox.open();
    let answers = app.inbox.new_answers();
    let mut about = Vec::new();
    if !open.is_empty() {
        about.push(format!("{} waiting", app.inbox.at_least(open.len())));
    }
    if !answers.is_empty() {
        let new = text::plural(answers.len() as u64, "new answer", "new answers");
        about.push(new);
    }
    let is_narrow = theme::is_narrow(ui.ctx());
    let new = |app: &mut App, ui: &mut Ui| overview::new_message(app, ui, is_narrow);
    let about = about.join(", ");
    super::header_with(app, ui, &about, new, |app, ui| match is_narrow {
        true => places::choice(app, ui),
        false => {
            kit::text(ui, "Home", theme::bold(theme::TITLE), None);
        }
    });
    kit::column(ui, "home", f32::INFINITY, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        if !open.is_empty() {
            map::way(app, ui);
        }
        // What waits comes first, and the map has the whole width below it.
        let has_new = !answers.is_empty() || updates::has_part(app);
        pair(
            app,
            ui,
            has_new,
            |app, ui| {
                updates::running(app, ui);
                asked_first(app, ui, &open);
                match open.is_empty() {
                    true => offer::show(app, ui),
                    false => kit::later(ui, |ui| offer::show(app, ui)),
                }
                needs_look::show(app, ui);
            },
            |app, ui| {
                // The main button is for what waits.
                kit::later(ui, |ui| updates::part(app, ui));
                new_answers(app, ui, &answers);
            },
        );
        map::show(app, ui);
        let has_tasks = !app.tasks().is_empty();
        pair(
            app,
            ui,
            has_tasks,
            |app, ui| {
                tasks::part(app, ui);
                guide::quiet(app, ui);
            },
            |app, ui| home_rows::places(app, ui, open.len()),
        );
    });
}

/// Two parts beside each other, if there is something for both and the room for it.
/// Otherwise they are one below the other, in a width that can be read.
fn pair(
    app: &mut App,
    ui: &mut Ui,
    has_both: bool,
    first: impl FnOnce(&mut App, &mut Ui),
    second: impl FnOnce(&mut App, &mut Ui),
) {
    let all = ui.available_width();
    if app.width < BESIDE || !has_both {
        column(ui, all.min(theme::WIDEST), |ui| {
            first(app, ui);
            second(app, ui);
        });
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = BETWEEN;
        let aside = (all * 0.3).clamp(*ASIDE.start(), *ASIDE.end());
        column(ui, all - aside - BETWEEN, |ui| first(app, ui));
        column(ui, aside, |ui| second(app, ui));
    });
}

fn column(ui: &mut Ui, width: f32, contents: impl FnOnce(&mut Ui)) {
    let down = Layout::top_down(Align::Min);
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.x = 8.0;
        contents(ui);
    });
}

/// Below a part.
pub const AFTER: f32 = 4.0;

/// Returns whether more is wanted.
fn more(ui: &mut Ui, left: usize) -> bool {
    left > 0 && ui.add(Button::new(&format!("Show {left} more"))).clicked()
}

/// What waits, and what the room still needs. If nothing waits, there is only the list.
fn asked_first(app: &mut App, ui: &mut Ui, open: &[InboxItem]) {
    let status = app.model.status.as_ref();
    let starts = status.is_some_and(|one| matches!(one.roles.leading, Leading::Starting { .. }));
    if !open.is_empty() || starts || !guide::is_on_home(app) {
        waiting(app, ui, open);
    }
    guide::part(app, ui);
}

fn waiting(app: &mut App, ui: &mut Ui, open: &[InboxItem]) {
    kit::section_title(ui, "Waiting for you", |_| {});
    failure(app, ui);
    if let Some(status) = app.model.status.clone()
        && matches!(status.roles.leading, Leading::Starting { .. })
    {
        lead::card(app, ui, &status);
    }
    if open.is_empty() {
        nothing(app, ui);
    }
    let first = match theme::is_small(ui) {
        true => FIRST_CARDS_SMALL,
        false => FIRST_CARDS,
    };
    let shown = open.len().min(first + app.home.cards);
    let next = approvals::next(app).map(|entry| key_of(&entry));
    for (index, entry) in open[..shown].iter().enumerate() {
        let first = next.as_ref() == Some(&key_of(entry));
        // The first is the one to answer now.
        match index {
            0 => waits(app, ui, entry, first),
            _ => kit::later(ui, |ui| waits(app, ui, entry, first)),
        }
    }
    dialogs::ended(app, ui);
    if more(ui, open.len() - shown) {
        app.home.cards += MORE;
    }
    let is_message = |entry: &InboxItem| matches!(entry.what, Waiting::Approval { .. });
    if open.iter().any(is_message) {
        kit::note(
            ui,
            "If murmur asks you too often about messages, set the receiving agent's policy to \
             Auto on its page. Messages from your other agents then reach it at once, \
             and can start work before you have read them.",
        );
    }
    ui.add_space(AFTER);
}

/// Without the list, only what the shown room says is there.
fn failure(app: &App, ui: &mut Ui) {
    let Some(failure) = app.inbox.failure.as_ref() else {
        return;
    };
    if !app.model.is_online() {
        return;
    }
    let message = text::clean(&failure.message);
    ui.horizontal_top(|ui| {
        kit::icon(ui, icons::WARNING, theme::ICON, Tone::Warn);
        kit::note(ui, format!("Other rooms may have more: {message}"));
    });
    if ui.add(Button::new("Try again")).clicked() {
        app.link.look();
    }
}

fn nothing(app: &App, ui: &mut Ui) {
    kit::block(ui, |ui| {
        if !app.inbox.is_loaded() {
            kit::faint(ui, "Looking in all rooms");
            return;
        }
        ui.horizontal(|ui| {
            kit::icon(ui, icons::CHECK_CIRCLE, theme::ICON_CARD, Tone::Good);
            let font = theme::medium(theme::BODY);
            kit::text(ui, "Nothing waits for you", font, None);
        });
        kit::note(
            ui,
            "Questions from your agents appear here, and messages between agents that need your \
             approval, from every room.",
        );
    });
}

/// The agent that waits, unless it is the Human's own message.
pub fn who_waits(app: &App, entry: &InboxItem) -> Option<Address> {
    match &entry.what {
        Waiting::Approval { item } | Waiting::Question { item } | Waiting::Dialog { item } => {
            who_asks(app, &entry.room, item)
        }
        Waiting::Change { change } => changes::wisher_of(change),
        _ => None,
    }
}

pub fn who_asks(app: &App, room: &str, item: &Item) -> Option<Address> {
    let names = app.names_in(room);
    match &item.event {
        Event::Question(question) => Some(names.asker(item, &question.from)),
        Event::Dialog(dialog) => Some(names.asker(item, &dialog.from)),
        _ => names.author(item, threads::message(item)?),
    }
}

/// A card and whose it is. The keys act on it as a whole once it is marked.
fn waits(app: &mut App, ui: &mut Ui, entry: &InboxItem, first: bool) {
    let id = keys::card_id(&key_of(entry));
    let several = app.rooms().len() > 1;
    let drawn = ui.push_id(id, |ui| {
        if several {
            ui.spacing_mut().item_spacing.y = 6.0;
            kit::line(ui, 18.0, |ui| whose(app, ui, entry));
        }
        ui.spacing_mut().item_spacing.y = 12.0;
        card(app, ui, entry, first);
    });
    let rect = drawn.response.rect;
    // Not for the pointer, which has the buttons in it.
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    let name = top::title(app, entry);
    response.widget_info(|| WidgetInfo::labeled(Role::Group, true, &name));
    kit::marks::note(ui, id, rect, false);
    kit::focus_ring(ui, &response, theme::ROUND);
}

/// The way to what an agent did before it asked, at the right end of a line of
/// its card.
pub fn its_work(app: &mut App, ui: &mut Ui, room: &str, who: Option<Address>) {
    // There the work is beside the card.
    let Some(who) = who.filter(|_| !app.herdr.is_open) else {
        return;
    };
    let name = format!("See the work of {}", app.words_in(room, &who));
    let see = Button::new("See its work").named(&name).icon(icons::WRENCH);
    let see = see.small().tip("V").blocked(app.cannot_go(room));
    if ui.add(see).clicked() && !app.inbox.is_settling() {
        let spot = Spot {
            room: room.to_owned(),
            view: View::Work,
            who: Some(Recipient::Agent(who)),
        };
        app.go_to(ui.ctx(), spot);
    }
}

/// The same below everything else.
pub fn its_work_below(app: &mut App, ui: &mut Ui, room: &str, who: Option<Address>) {
    if who.is_some() && !app.herdr.is_open {
        kit::small_controls(ui, |ui| {
            kit::right(ui, |ui| its_work(app, ui, room, who));
        });
    }
}

/// Names the room of something, if there are several.
pub fn whose(app: &App, ui: &mut Ui, entry: &InboxItem) {
    if app.rooms().len() < 2 {
        return;
    }
    let room = app.rooms().iter().find(|s| s.id == entry.room);
    let mark = room.and_then(people::mark);
    let p = Palette::of(ui);
    ui.spacing_mut().item_spacing.x = 5.0;
    let color = if mark.is_some() { p.guest } else { p.soft };
    kit::icon_in(ui, icons::STACK, theme::ICON_SMALL, color);
    let font = theme::medium(theme::SMALL);
    kit::text(ui, entry.room_name.as_str(), font.clone(), None);
    if let Some(mark) = mark {
        kit::text_in(
            ui,
            mark,
            theme::regular(theme::SMALL),
            p.actor(Actor::Guest),
        );
    }
}

pub fn card(app: &mut App, ui: &mut Ui, entry: &InboxItem, first: bool) {
    let room = &entry.room;
    match &entry.what {
        Waiting::Approval { item } => approvals::card(app, ui, room, item, first),
        Waiting::Question { item } => questions::card(app, ui, room, item),
        Waiting::Dialog { item } => dialogs::card(app, ui, room, item),
        // Of another room only this much is known.
        Waiting::Leaderless { agent, since } if !app.is_here(room) => {
            lead::elsewhere(app, ui, room, agent, *since);
        }
        Waiting::Leaderless { .. } => {
            if let Some(status) = app.model.status.clone() {
                lead::card(app, ui, &status);
            }
        }
        Waiting::Change { change } => changes::card(app, ui, room, change),
        Waiting::Task { task, wish } => task_card::show(app, ui, room, task, *wish),
        Waiting::Context { proposal } => texts::card(app, ui, entry, proposal),
        Waiting::Versions { versions } => updates::versions(app, ui, room, versions),
        Waiting::Role { .. } | Waiting::Answer { .. } | Waiting::Update { .. } => {}
    }
}

fn new_answers(app: &mut App, ui: &mut Ui, all: &[InboxItem]) {
    if all.is_empty() {
        return;
    }
    kit::section_title(ui, "New answers", |ui| {
        let read = Button::new("Mark all as read").icon(icons::CHECKS);
        if ui.add(read.blocked(app.model.blocked())).clicked() {
            app.mark_read(ui.ctx(), all, true);
        }
    });
    let shown = all.len().min(FIRST_ANSWERS + app.home.answers);
    home_rows::list(ui, |ui| {
        for entry in &all[..shown] {
            if !home_rows::answer(app, ui, entry) {
                continue;
            }
            app.mark_read(ui.ctx(), std::slice::from_ref(entry), true);
            if let Some((agent, group)) = answerer(app, entry) {
                let view = match group {
                    Some(_) => View::Messages,
                    None => View::Work,
                };
                let spot = Spot {
                    room: entry.room.clone(),
                    view,
                    who: Some(group.unwrap_or(agent)),
                };
                app.go_to(ui.ctx(), spot);
            }
        }
    });
    if more(ui, all.len() - shown) {
        app.home.answers += MORE;
    }
    ui.add_space(AFTER);
}
