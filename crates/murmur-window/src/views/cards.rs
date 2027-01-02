//! What the cards for dialogs, takeovers and the lead have in common.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use eframe::egui::{
    Align, Color32, Label, Layout, Rect, Response, RichText, Sense, Ui, UiBuilder, Vec2, pos2,
};
use murmur_proto::{EntryId, Item, Leading, Status};

use super::{begin::Begin, choices::Draft};
use crate::{
    action::Action,
    app::{App, View},
    herdr::look,
    icons,
    inbox::Key,
    kit::{self, Button},
    share::Shares,
    theme::{self, Palette, Tone},
};

/// After the cards moved, the pointer may be on another one than was meant.
const SETTLE: Duration = Duration::from_millis(600);
/// How many that ended elsewhere are kept.
const MAX_ENDED: usize = 5;
const FOLLOWING: f32 = 13.0;
/// The buttons of a card, with what follows from them at the right.
pub const ACTION: f32 = 244.0;
const BESIDE: f32 = 16.0;

/// What belongs to the cards of one room.
#[derive(Default)]
pub struct Cards {
    /// What was picked and written for each question of a dialog.
    pub drafts: HashMap<EntryId, Vec<Draft>>,
    /// Which question of a dialog is on screen.
    pub steps: HashMap<EntryId, usize>,
    /// When another question came, after which a second press does not send yet.
    turned: Option<Instant>,
    /// Those that were answered here.
    answered: HashSet<EntryId>,
    /// All that were open before.
    listed: Vec<Item>,
    pub ended: Vec<Ended>,
    /// Which cards were there before, from the top.
    places: Vec<Option<EntryId>>,
    moved: Option<Instant>,
    /// Where a new lead is to start.
    pub begin: Begin,
}

/// A dialog that ended elsewhere.
pub struct Ended {
    pub item: Item,
    /// The Human had begun to answer it.
    pub touched: bool,
    pub at: Instant,
}

impl Cards {
    pub fn answered(&mut self, dialog: EntryId) {
        self.answered.insert(dialog);
        self.drafts.remove(&dialog);
        self.steps.remove(&dialog);
    }

    /// Something vanished, so what is below is in another place now.
    pub fn moved(&mut self) {
        self.moved = Some(Instant::now());
    }

    /// Shows another question of a dialog.
    pub fn turn(&mut self, dialog: EntryId, step: usize) {
        self.steps.insert(dialog, step);
        self.turned = Some(Instant::now());
    }

    pub fn has_turned(&self) -> bool {
        self.turned.is_some_and(|turned| turned.elapsed() < SETTLE)
    }

    fn is_steady(&self) -> bool {
        self.moved.is_none_or(|moved| moved.elapsed() > SETTLE)
    }
}

/// Drafts stay with their room, also when it is answered from another one.
pub fn of<'a>(app: &'a mut App, room: &str) -> &'a mut Cards {
    if Shares::is_key(room) {
        return app.shares.cards(room);
    }
    if app.is_here(room) {
        return &mut app.talk.cards;
    }
    &mut app.elsewhere.entry(room.to_owned()).or_default().cards
}

/// The same to look at.
fn seen<'a>(app: &'a App, room: &str) -> Option<&'a Cards> {
    if Shares::is_key(room) {
        return app.shares.cards_seen(room);
    }
    if app.is_here(room) {
        return Some(&app.talk.cards);
    }
    app.elsewhere.get(room).map(|talk| &talk.cards)
}

pub fn is_answered(app: &App, room: &str, dialog: EntryId) -> bool {
    seen(app, room).is_some_and(|cards| cards.answered.contains(&dialog))
}

/// Whether a click is meant for what is under the pointer.
pub fn is_steady(app: &App) -> bool {
    app.talk.cards.is_steady() && !app.inbox.is_settling()
}

/// Forgets what was written in other rooms about dialogs that have ended.
/// `open` has all that are open in them.
pub fn settle_elsewhere(app: &mut App, open: &HashSet<Key>) {
    for (room, talk) in &mut app.elsewhere {
        let is_open = |id: &EntryId| open.contains(&(room.clone(), Some(*id)));
        talk.cards.drafts.retain(|id, _| is_open(id));
        talk.cards.steps.retain(|id, _| is_open(id));
        talk.cards.answered.retain(is_open);
    }
}

pub fn is_leaderless(status: &Status) -> bool {
    matches!(status.roles.leading, Leading::Away { .. })
}

/// Compares what is open with what was open before. What ended elsewhere while
/// the Human was at it does not just vanish.
pub fn settle(app: &mut App) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let requests = status.role_requests.iter().map(|request| Some(request.id));
    let leading = is_leaderless(&status).then_some(None);
    let is_open = |id: EntryId| status.dialogs.iter().any(|item| item.id == id);
    // Kept from before the window was closed, and the dialog has ended since.
    let cards = &mut app.talk.cards;
    let was_open = |id: EntryId| cards.listed.iter().any(|item| item.id == id);
    cards.drafts.retain(|id, _| is_open(*id) || was_open(*id));
    let dialogs = status.dialogs.iter().map(|item| Some(item.id));
    let places: Vec<_> = requests.chain(leading).chain(dialogs).collect();
    if places == app.talk.cards.places {
        return;
    }
    let is_watched = app.view == View::Home;
    let before = std::mem::replace(&mut app.talk.cards.listed, status.dialogs.clone());
    for item in before.into_iter().filter(|item| !is_open(item.id)) {
        let drafts = app.talk.cards.drafts.get(&item.id);
        let touched = drafts.is_some_and(|drafts| drafts.iter().any(Draft::is_touched));
        let is_own =
            app.talk.cards.answered.contains(&item.id) || is_sending(app, &app.here(), item.id);
        if !is_own && (touched || is_watched) {
            let at = Instant::now();
            app.talk.cards.ended.push(Ended { item, touched, at });
        }
    }
    let cards = &mut app.talk.cards;
    let surplus = cards.ended.len().saturating_sub(MAX_ENDED);
    cards.ended.drain(..surplus);
    cards.drafts.retain(|id, _| is_open(*id));
    cards.steps.retain(|id, _| is_open(*id));
    cards.answered.retain(|id| is_open(*id));
    // Another one at the end moves nothing.
    if !places.starts_with(&cards.places) {
        cards.moved();
    }
    cards.places = places;
}

pub fn is_sending(app: &App, room: &str, id: EntryId) -> bool {
    app.is_pending_in(
        room,
        |action| matches!(action, Action::Dialog { dialog, .. } if *dialog == id),
    )
}

/// What a button needs if there is a PIN that was not given yet. Whether another
/// room has one is only known once it asks for it.
pub fn needs_pin(app: &App, room: &str) -> &'static str {
    if app.is_here(room) && app.model.is_locked() {
        " Needs your PIN."
    } else {
        ""
    }
}

/// The title of a card. It wraps, because the decision depends on it.
pub fn title(ui: &mut Ui, glyph: &str, color: Color32, title: &str, about: &str) {
    ui.horizontal_top(|ui| {
        kit::icon_in(ui, glyph, theme::ICON_CARD, color);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            strong(ui, title);
            kit::details(ui, about);
        });
    });
}

/// Bold text that wraps.
pub fn strong(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).font(theme::bold(theme::BODY))).wrap());
}

/// What the Human has to know before pressing a button.
pub fn caution(ui: &mut Ui, text: &str) {
    let color = Palette::of(ui).warn;
    ui.horizontal_top(|ui| {
        kit::icon(ui, icons::WARNING, theme::ICON_LIST, Tone::Warn);
        ui.add(Label::new(look::lined(RichText::new(text).color(color))).wrap());
    });
}

/// A button and what follows from it: beside it, or below on a small window.
pub fn outcome<R>(ui: &mut Ui, about: &str, action: impl FnOnce(&mut Ui) -> R) -> R {
    if theme::is_small(ui) || look::is_on(ui) {
        return ui
            .vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let result = action(ui);
                following(ui, about);
                result
            })
            .inner;
    }
    let (p, control) = (Palette::of(ui), theme::control(ui));
    let space = ui.available_width() - ACTION - BESIDE;
    let font = theme::regular(FOLLOWING);
    let text = ui.painter().layout(about.into(), font, p.soft, space);
    let text = text.size().y;
    let size = Vec2::new(ui.available_width(), text.max(control));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut part = |left: f32, width: f32, height: f32| {
        let corner = pos2(left, rect.center().y - height / 2.0);
        let place = Rect::from_min_size(corner, Vec2::new(width, height));
        let down = Layout::top_down(Align::Min);
        ui.new_child(
            UiBuilder::new()
                .id_salt(left as i32)
                .max_rect(place)
                .layout(down),
        )
    };
    let result = action(&mut part(rect.left(), ACTION, control));
    following(&mut part(rect.left() + ACTION + BESIDE, space, text), about);
    result
}

/// What follows from a button.
fn following(ui: &mut Ui, about: &str) {
    let about = RichText::new(about).font(theme::regular(FOLLOWING));
    ui.add(Label::new(about.color(Palette::of(ui).soft)).wrap());
}

/// How far such buttons are apart.
pub fn between(ui: &Ui) -> f32 {
    if theme::is_small(ui) { 14.0 } else { 10.0 }
}

/// The same with an ordinary button. Returns whether it was pressed.
pub fn press(ui: &mut Ui, button: Button<'_>, about: &str) -> bool {
    outcome(ui, about, |ui| ui.add(button.wide())).clicked()
}

/// The same with what follows from it always below.
pub fn pressing(ui: &mut Ui, button: Button<'_>, about: &str) -> Response {
    if theme::is_small(ui) || look::is_on(ui) {
        return outcome(ui, about, |ui| ui.add(button.wide()));
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let response = ui.add(button);
        following(ui, about);
        response
    })
    .inner
}
