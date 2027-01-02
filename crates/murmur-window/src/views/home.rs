//! The Inbox, which is the first screen: all that waits for the Human, in all rooms, and
//! below or beside it what is new and where to go on. Nothing here changes the room that
//! is shown, except going to a place in another one.

mod answered;
mod choice;
mod sections;
mod waiting;

use std::collections::HashSet;

use eframe::egui::{Align, Layout, Pos2, Ui, Vec2};
use murmur_core::{Address, Recipient};
use murmur_proto::{Event, InboxItem, Item, Waiting};

use super::{
    approvals, around, changes, dialogs, guide, home_rows, lead, limits, map, overview, places,
    questions, shared, task_card, tasks, texts, updates, wishes,
};
use crate::{
    app::{App, View},
    icons,
    inbox::{Key, key_of},
    kit::{self, Button},
    people,
    place::Spot,
    share::Shares,
    text,
    theme::{self, Actor, Palette},
    threads,
};

pub use self::{choice::step, sections::all};

/// From this width on there are two columns.
const BESIDE: f32 = 860.0;
/// The width of the second one, and the space between them.
const ASIDE: std::ops::RangeInclusive<f32> = 300.0..=380.0;
const BETWEEN: f32 = 48.0;
/// Cards and answers that are shown at first.
const FIRST_CARDS: usize = 8;
const FIRST_ANSWERS: usize = 3;
const MORE: usize = 10;

/// What the Human wants to see.
#[derive(Default)]
pub struct Home {
    /// How many more cards and answers.
    cards: usize,
    answers: usize,
    sieve: sections::Sieve,
    /// The card on screen where there is only one, and its place.
    at: Option<Key>,
    place: usize,
    /// A card to go to once it is drawn.
    reach: Option<Key>,
    is_turned: bool,
    /// Where a finger began to go over the card.
    swipe: Option<Pos2>,
    pub map: map::Map,
    /// Messages that are shown in full.
    pub whole: HashSet<Key>,
    /// Whether the pointer was used last, and not a key.
    is_pressed: bool,
}

impl Home {
    /// Shows a card, or the first one, whatever was chosen before.
    pub fn show(&mut self, card: Option<Key>) {
        self.sieve = sections::Sieve::default();
        self.at = card.clone();
        self.reach = card;
        self.is_turned = true;
    }

    /// Which one is on screen where there is only one.
    fn place_in(&self, left: &[InboxItem]) -> usize {
        let is_it = |entry: &InboxItem| self.at.as_ref() == Some(&key_of(entry));
        left.iter().position(is_it).unwrap_or(0)
    }

    /// After an answer the next one comes to the same place. Until all rooms are loaded
    /// there is no place to keep, and a wide window keeps none.
    fn keep_place(&mut self, left: &[InboxItem], is_kept: bool) {
        if !is_kept {
            return;
        }
        let is_it = |entry: &InboxItem| self.at.as_ref() == Some(&key_of(entry));
        if let Some(place) = left.iter().position(is_it) {
            self.place = place;
        } else if let Some(last) = left.len().checked_sub(1) {
            self.place = match self.at {
                Some(_) => self.place.min(last),
                None => 0,
            };
            self.at = Some(key_of(&left[self.place]));
        }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    app.home.is_pressed = ui.input(|input| {
        let is_key = |event: &eframe::egui::Event| {
            matches!(event, eframe::egui::Event::Key { pressed: true, .. })
        };
        input.pointer.any_pressed() || app.home.is_pressed && !input.events.iter().any(is_key)
    });
    let open = all(app);
    let left = app.home.sieve.sift(&open);
    let answers = app.inbox.new_answers();
    let answered = app.inbox.answered.now();
    let mut about = Vec::new();
    let count = open.len() + app.shares.count();
    if count > 0 {
        about.push(format!("{} waiting", app.inbox.at_least(count)));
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
            kit::text(ui, View::Home.name(), theme::bold(theme::TITLE), None);
        }
    });
    let waits = |app: &mut App, ui: &mut Ui| {
        guide::part(app, ui);
        updates::running(app, ui);
        waiting::show(app, ui, count > 0, &left);
        shared::places::inbox(app, ui);
    };
    let side = |app: &mut App, ui: &mut Ui| {
        answered::new(app, ui, &answers);
        answered::show(app, ui, &answered);
        home_rows::places(app, ui, open.len());
    };
    let rest = |app: &mut App, ui: &mut Ui| {
        tasks::part(app, ui);
        guide::quiet(app, ui);
    };
    kit::column(ui, "home", f32::INFINITY, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        choice::line(app, ui, &open, &left);
        let all = ui.available_width();
        let has_side = !answers.is_empty() || !answered.is_empty() || home_rows::has_places(app);
        if app.width < BESIDE || !has_side {
            column(ui, all.min(theme::WIDEST), |ui| {
                waits(app, ui);
                side(app, ui);
                rest(app, ui);
            });
            return;
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = BETWEEN;
            let aside = (all * 0.32).clamp(*ASIDE.start(), *ASIDE.end());
            column(ui, all - aside - BETWEEN, |ui| {
                waits(app, ui);
                rest(app, ui);
            });
            column(ui, aside, |ui| side(app, ui));
        });
    });
}

pub(super) fn column(ui: &mut Ui, width: f32, contents: impl FnOnce(&mut Ui)) {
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

/// The way to what an agent did before it asked, at the right end of a line of
/// its card.
pub fn its_work(app: &mut App, ui: &mut Ui, room: &str, who: Option<Address>) {
    // There the work is beside the card.
    let Some(who) = who.filter(|_| app.has_view()) else {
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
    if who.is_some() && app.has_view() && !Shares::is_key(room) {
        kit::small_controls(ui, |ui| {
            its_work(app, ui, room, who);
        });
    }
}

/// Names the room of something, if there are several.
pub fn whose(app: &App, ui: &mut Ui, entry: &InboxItem) {
    if app.rooms().len() < 2 || entry.is_of_router() {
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
        Waiting::Leaderless {
            agent,
            since,
            removed,
        } if !app.is_here(room) => {
            lead::elsewhere(app, ui, room, (agent, *since, *removed));
        }
        Waiting::Leaderless { .. } => {
            if let Some(status) = app.model.status.clone() {
                lead::card(app, ui, &status);
            }
        }
        Waiting::Change { change } => changes::card(app, ui, room, change),
        Waiting::Task { task, wish } => task_card::show(app, ui, room, task, *wish),
        Waiting::Context { proposal } => texts::card(app, ui, entry, proposal),
        Waiting::Wish { wish } => wishes::card(app, ui, room, wish),
        Waiting::Knock { knock } => around::knock(app, ui, room, knock),
        Waiting::NetAnswer { asked } => around::answered(app, ui, asked),
        Waiting::Limit { .. } | Waiting::Rule { .. } => limits::card(app, ui, room, entry),
        Waiting::Versions { versions } => updates::versions(app, ui, room, versions),
        // `Role` is of a murmur before 0.9. Nothing asks for it any more.
        Waiting::Role { .. } | Waiting::Answer { .. } | Waiting::Update { .. } => {}
    }
}
