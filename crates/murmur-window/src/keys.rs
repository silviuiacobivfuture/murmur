//! All keys of the window in one list, for what they do and for the help, as on
//! the page. Letters work only while nobody types, and only without Ctrl, Alt
//! or Shift. The dialogs have keys of their own, and so has
//! herdr after Ctrl+B. They count in a view there too, and beside an agent those with Alt.

mod acts;
mod answer;
mod list;

pub use answer::{card_id, open_card};
pub use list::all;

use std::time::Instant;

use eframe::egui::{Context, Event, FocusDirection, Id, Key, Modifiers, Popup, Rect, Response, Ui};

use crate::{
    app::{App, View},
    inbox,
    kit::marks::{self, Place, Scroll},
    views::{find_here, settings},
};

/// Where a key is told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Here,
    Everywhere,
    Writing,
}

type Run = fn(&mut App, &Context) -> bool;

/// What does it. A key returns whether there was something to do.
#[derive(Clone, Copy)]
enum Does {
    Run(Run),
    /// One of `actions.rs`.
    Deed(fn(&mut App, &Context)),
    /// egui or a field does it.
    Nothing,
}

impl Does {
    fn is_ours(self) -> bool {
        !matches!(self, Self::Nothing)
    }
}

/// What is pressed, what that does in words, when it works, and what does it.
#[derive(Clone, Copy)]
pub struct Binding {
    pub group: Group,
    /// Those apart by a space do the same.
    pub presses: &'static str,
    /// Empty for those that have another name on the list.
    pub about: &'static str,
    works: fn(&App) -> bool,
    run: Does,
}

/// What keys have asked for, until the view does it.
#[derive(Default)]
pub struct Asked {
    /// Until a moment after that no key answers, because a card was marked for
    /// the Human.
    marked: Option<Instant>,
    /// The button of a card that gets the focus: whether it is Allow.
    pub button: Option<(inbox::Key, bool)>,
    /// The same for one of the answers that an agent offers.
    pub option: Option<(inbox::Key, usize)>,
    /// The card in which something can be written.
    pub field: Option<inbox::Key>,
    pub rooms: bool,
    search: bool,
    has_search: bool,
    /// The text field that had the focus.
    pub wrote_in: Option<(Id, Rect)>,
}

impl Asked {
    pub fn takes_field(&mut self, key: &inbox::Key) -> bool {
        self.field.take_if(|field| field == key).is_some()
    }

    pub fn takes_button(&mut self, key: &inbox::Key) -> Option<bool> {
        let button = self.button.take_if(|(card, _)| card == key);
        button.map(|(_, allow)| allow)
    }

    pub fn takes_option(&mut self, key: &inbox::Key) -> Option<usize> {
        let option = self.option.take_if(|(card, _)| card == key);
        option.map(|(_, place)| place)
    }

    /// No key answers for a moment, because another card came.
    pub fn rest(&mut self) {
        self.marked = Some(Instant::now());
    }

    /// Tells of the field that searches in the view.
    pub fn searches(&mut self, ui: &Ui, field: &Response, length: usize) {
        self.has_search = true;
        if std::mem::take(&mut self.search) {
            field.request_focus();
            acts::select_all(ui.ctx(), field.id, length);
        }
    }
}

impl Binding {
    /// Whether the help tells of it now.
    pub fn is_told(&self, app: &App) -> bool {
        !self.about.is_empty()
            && (self.works)(app)
            && self.shown(app.prefs.has_letters()).next().is_some()
    }

    /// The keys that work with or without those of one letter.
    pub fn shown(&self, letters: bool) -> impl Iterator<Item = &'static str> {
        let all = self.presses.split(' ');
        all.filter(move |press| letters || !is_letter(press) && *press != "1–9")
    }
}

/// Whether it can be turned off, because speaking to the computer types it.
fn is_letter(press: &str) -> bool {
    press.chars().count() == 1 && press != "?"
}

/// Such as `ctrl+k`, `alt+n`, `j` or `enter`.
fn name(key: Key, modifiers: Modifiers) -> Option<String> {
    let name = match key {
        Key::ArrowDown => "down",
        Key::ArrowUp => "up",
        Key::Slash => "/",
        Key::Questionmark => "?",
        other => other.name(),
    };
    let name = name.to_lowercase();
    let is_word = name.len() == 1 && name.starts_with(|c: char| c.is_ascii_alphanumeric());
    let Modifiers {
        alt,
        ctrl,
        shift,
        command,
        ..
    } = modifiers;
    match (command, alt, shift) {
        (true, false, false) => Some(format!("ctrl+{name}")),
        (true, false, true) => Some(format!("ctrl+shift+{name}")),
        (false, true, false) if !ctrl => Some(format!("alt+{name}")),
        (false, false, false) if !ctrl => Some(name),
        // Where a keyboard has no key for menus.
        (false, false, true) if !ctrl && key == Key::F10 => Some("shift+f10".into()),
        // Some keyboards have `/` and `?` on it.
        (false, false, true) if !ctrl && !is_word && name.len() == 1 => Some(name),
        _ => None,
    }
}

/// Does what the pressed keys are for, before the view is drawn.
pub fn act(app: &mut App, ctx: &Context) {
    app.asked.search = false;
    marks_the_field(app, ctx);
    act_on(app, ctx);
    // The view that is drawn now tells it again.
    app.asked.has_search = false;
}

fn act_on(app: &mut App, ctx: &Context) {
    // The menus at the pointer are none of those that egui counts.
    let has_menu = app.moving.menu.is_some()
        || (app.board.lifted.as_ref()).is_some_and(|lifted| lifted.is_menu());
    if app.overlay.is_some() || Popup::is_any_open(ctx) || has_menu {
        return;
    }
    let events = ctx.input(|input| input.events.clone());
    for event in &events {
        let Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = event
        else {
            continue;
        };
        let Some(name) = name(*key, *modifiers) else {
            continue;
        };
        if press(app, ctx, &name, *repeat) {
            take(ctx, event, name.len() == 1);
        }
        // What opened has keys of its own.
        if app.overlay.is_some() {
            break;
        }
    }
}

/// The key must not also act in the view, nor be typed in a field that has just
/// got the focus.
fn take(ctx: &Context, event: &Event, is_typed: bool) {
    ctx.input_mut(|input| {
        let events = &mut input.events;
        events.retain(|other| other != event && !(is_typed && matches!(other, Event::Text(_))));
    });
}

/// The view that `1` or `ctrl+1` opens.
fn view_of(name: &str) -> Option<View> {
    let place: usize = name.trim_start_matches("ctrl+").parse().ok()?;
    View::TABS.get(place.checked_sub(1)?).copied()
}

/// Returns whether the key was used.
fn press(app: &mut App, ctx: &Context, name: &str, held: bool) -> bool {
    let is_arrow = matches!(name, "up" | "down");
    // Beside an agent of herdr a letter is for its line, or for its choices.
    let is_apart =
        name.starts_with("alt+") || (name.starts_with("ctrl+") && view_of(name).is_some());
    if !is_apart && app.types_beside() {
        return false;
    }
    if app.typing {
        if name == "escape" {
            return leave_field(app, ctx);
        }
        if name != "f1" && !name.starts_with("ctrl+") && !name.starts_with("alt+") {
            return false;
        }
    }
    if is_letter(name) && !app.prefs.has_letters() {
        return false;
    }
    let moves = is_arrow || name.contains("page") || matches!(name, "j" | "k");
    let moves = moves || matches!(name, "alt+down" | "alt+up");
    // Held down, a key could act on more than the Human has seen.
    if held && !moves {
        let is_told = |one: &Binding| one.presses.split(' ').any(|press| press == name);
        return matches!(name, "enter" | "space")
            || view_of(name).is_some()
            || all().any(|one| one.run.is_ours() && is_told(&one));
    }
    if is_arrow && marks::is_in_choice(ctx) {
        return false;
    }
    if is_arrow && marks::place(ctx) == Place::Messages {
        let by = if name == "up" { -1.0 } else { 1.0 };
        marks::scroll(ctx, Scroll::Lines(by));
        return true;
    }
    if matches!(name, "pageup" | "pagedown") {
        let by = if name == "pageup" { -1.0 } else { 1.0 };
        marks::scroll(ctx, Scroll::Pages(by));
        return true;
    }
    if let Ok(number) = name.parse()
        && answer::choose(app, ctx, number)
    {
        return true;
    }
    if let Some(view) = view_of(name) {
        app.go_to_tab(view);
        app.talk.focus = view == View::Messages && name.starts_with("ctrl+");
        return true;
    }
    let is_it = |one: &Binding| {
        one.run.is_ours() && one.presses.split(' ').any(|press| press == name) && (one.works)(app)
    };
    match all().find(is_it).map(|one| one.run) {
        Some(Does::Run(run)) => run(app, ctx),
        Some(Does::Deed(run)) => {
            run(app, ctx);
            true
        }
        _ => false,
    }
}

/// Remembers the field that has the focus, since egui takes it on Escape before
/// the frame starts.
fn marks_the_field(app: &mut App, ctx: &Context) {
    if ctx.text_edit_focused()
        && let Some(id) = ctx.memory(|memory| memory.focused())
        && let Some(field) = ctx.read_response(id)
    {
        app.asked.wrote_in = Some((id, field.rect));
    }
}

/// What is around the field is marked then, so that the keys go on from there.
fn leave_field(app: &mut App, ctx: &Context) -> bool {
    app.typing = false;
    ctx.memory_mut(|memory| memory.move_focus(FocusDirection::None));
    match app.asked.wrote_in.take() {
        Some((id, _)) if id == Id::unique("composer") => marks::ask(ctx, Place::Messages),
        Some((id, _)) if id == find_here::field() => {
            find_here::close(app);
            marks::ask(ctx, Place::Messages);
        }
        // The first Escape only clears it.
        Some((id, _)) if id == settings::field() && settings::clear(ctx) => {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        Some((_, rect)) => {
            if let Some(card) = marks::around(ctx, rect) {
                marks::mark(ctx, card.id);
            }
        }
        None => {}
    }
    true
}

#[cfg(test)]
mod tests;
