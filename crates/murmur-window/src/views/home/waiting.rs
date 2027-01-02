//! The groups of the Inbox with their cards: many on a wide window, and one at a time
//! where the window is small.

use eframe::egui::{Role, Sense, Ui, WidgetInfo};
use murmur_core::Policy;
use murmur_proto::{ApprovalOf, Change, InboxItem, Leading, RoomSettings, Waiting};

use super::{AFTER, FIRST_CARDS, MORE, card, choice, more, sections::Section, whose};
use crate::{
    app::App,
    icons,
    inbox::key_of,
    keys,
    kit::{self, Button},
    text,
    theme::{self, Tone},
    top,
    views::{dialogs, guide, lead, needs_look, offer, told, updates, waiting::is_answering},
};

/// Between two cards.
const BETWEEN: f32 = 16.0;

pub fn show(app: &mut App, ui: &mut Ui, has_any: bool, left: &[InboxItem]) {
    failure(app, ui);
    if !has_any && !guide::is_on_home(app) {
        nothing(app, ui);
    }
    dialogs::ended(app, ui);
    let is_small = theme::is_small(ui);
    app.home.keep_place(left, app.inbox.is_whole() && is_small);
    let shown = match is_small {
        true => {
            let place = app.home.place_in(left);
            &left[place.min(left.len())..(place + 1).min(left.len())]
        }
        false => &left[..left.len().min(FIRST_CARDS + app.home.cards)],
    };
    let is_open = |entry: &&InboxItem| matches!(&entry.what, Waiting::Approval { item } if !is_answering(app, &entry.room, item));
    let first = shown.iter().find(is_open).map(key_of);
    let mut is_top = true;
    let cards = ui.scope(|ui| {
        for section in Section::ALL {
            let is_its = |entry: &&InboxItem| Section::of(entry) == section;
            let cards: Vec<_> = shown.iter().filter(is_its).collect();
            let is_off = app.home.sieve.section.is_some_and(|one| one != section);
            if cards.is_empty() && (is_off || !has_beside(app, section)) {
                continue;
            }
            let count = left.iter().filter(is_its).count();
            head(ui, section, count, !cards.is_empty());
            for (index, entry) in cards.iter().enumerate() {
                if index > 0 {
                    ui.add_space(BETWEEN);
                }
                let first = first == Some(key_of(entry));
                // The first is the one to answer now.
                match std::mem::take(&mut is_top) {
                    true => waits(app, ui, entry, first),
                    false => kit::later(ui, |ui| waits(app, ui, entry, first)),
                }
            }
            if section == Section::Between && !cards.is_empty() {
                kit::later(ui, |ui| talk_freely(app, ui, &cards));
            }
            if !is_off {
                match is_top {
                    true => beside(app, ui, section),
                    // The main button is for what waits.
                    false => kit::later(ui, |ui| beside(app, ui, section)),
                }
            }
            ui.add_space(3.0 * AFTER);
        }
    });
    if is_small {
        choice::swipe(app, ui, cards.response.rect, left);
    } else if more(ui, left.len() - shown.len()) {
        app.home.cards += MORE;
    }
}

/// Its icon and its name, and what it is about.
fn head(ui: &mut Ui, section: Section, count: usize, has_cards: bool) {
    let about = section.about();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        kit::line(ui, 24.0, |ui| {
            kit::icon(ui, about.glyph, theme::ICON_CARD, about.tone);
            kit::heading(ui, about.title);
            if count > 0 {
                let font = theme::medium(theme::BODY);
                kit::text(ui, count.to_string(), font, Some(Tone::Plain));
            }
        });
    });
    if has_cards {
        kit::indented(ui, theme::ICON_CARD + 10.0, |ui| {
            kit::details(ui, about.about);
        });
        ui.add_space(AFTER);
    }
}

fn is_starting(app: &App) -> bool {
    let status = app.model.status.as_ref();
    status.is_some_and(|one| matches!(one.roles.leading, Leading::Starting { .. }))
}

/// Whether a group has something besides its cards.
fn has_beside(app: &App, section: Section) -> bool {
    match section {
        Section::Change => offer::is_made(app) || told::is_due(app) || needs_look::has_wishes(app),
        Section::Murmur => is_starting(app) || updates::has_part(app) || needs_look::has_any(app),
        _ => false,
    }
}

/// What can wait, and what leads to another place.
fn beside(app: &mut App, ui: &mut Ui, section: Section) {
    match section {
        Section::Change => {
            told::show(app, ui);
            offer::show(app, ui);
            needs_look::wishes(app, ui);
        }
        Section::Murmur => {
            if let Some(status) = app.model.status.clone().filter(|_| is_starting(app)) {
                lead::card(app, ui, &status);
            }
            updates::part(app, ui);
            needs_look::show(app, ui);
        }
        _ => {}
    }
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
            "All that needs an answer from you comes here, from every room: questions of \
             Claude, permissions, messages between agents, changes and tasks.",
        );
    });
}

/// A card and whose it is. The keys act on it as a whole once it is marked.
fn waits(app: &mut App, ui: &mut Ui, entry: &InboxItem, first: bool) {
    let key = key_of(entry);
    let id = keys::card_id(&key);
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
    // Around the card, and not over its edge.
    // Only for who uses the keys, as in a browser.
    // Always with a part of its own: what is below would else get other names at the first
    // press, and lose it.
    let has_ring = !app.home.is_pressed;
    ui.scope(|ui| {
        ui.set_clip_rect(ui.clip_rect().expand2(eframe::egui::vec2(10.0, 0.0)));
        let around = response.clone().with_new_rect(rect.expand(6.0));
        if has_ring {
            kit::focus_ring(ui, &around, theme::ROUND);
        }
    });
    if app.home.reach.take_if(|one| *one == key).is_some() {
        kit::marks::mark(ui.ctx(), id);
        if !theme::is_small(ui) {
            ui.scroll_to_rect(rect, None);
        }
    }
}

/// The way out of too many questions about messages. It opens the sheet that says what
/// changes, and asks for the PIN as everywhere.
fn talk_freely(app: &mut App, ui: &mut Ui, cards: &[&InboxItem]) {
    let is_auto = |now: &RoomSettings| now.approval == Some(Policy::Auto);
    let is_here = cards.iter().any(|entry| app.is_here(&entry.room))
        && app.model.guest().is_none()
        && !app.model.settings().is_some_and(is_auto);
    if !is_here {
        if !theme::is_small(ui) {
            kit::note(
                ui,
                "If murmur asks you too often about messages, set the receiving agent's policy \
                 to Auto on its page. Messages from your other agents then reach it at once, \
                 and can start work before you have read them.",
            );
        }
        return;
    }
    kit::note(
        ui,
        "If murmur asks you too often about messages, let your agents talk to each other. Their \
         messages then arrive at once, and can start work before you have read them.",
    );
    let free = Button::new("Let your agents talk to each other").blocked(app.model.blocked());
    if ui.add(free).clicked() {
        app.propose(Change::Approval {
            of: ApprovalOf::Room,
            policy: Some(Policy::Auto),
        });
    }
}
