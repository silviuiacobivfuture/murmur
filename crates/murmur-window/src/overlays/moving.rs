//! Moving an agent to another room. One sheet says before what changes, and nothing
//! happens without its yes. A move for a machine that is off waits until it is back.

mod changes;

use eframe::egui::{Id, Key, ScrollArea, Ui};
use murmur_core::Address;
use murmur_proto::{Area, Failure, MachineInfo, RoomInfo, Secret};

use super::{Next, failure_lines, focus_once, permit};
use crate::{
    app::App,
    icons,
    kit::{self, Button, CardRow, Field},
    look, names,
    names::Renames,
    people,
    theme::{self, Palette, Tone},
    views::all_rooms,
};

/// Its machine wants a yes of its own first, see `permit`.
const NEEDS_YES: [&str; 2] = ["control.not_allowed", "proof.paused"];
const NEEDS_PASSWORD: [&str; 2] = ["control.password_needed", "proof.password"];

pub struct MoveSheet {
    /// Without an agent or a room, the sheet asks for them first.
    who: Option<Address>,
    /// The ID of the room.
    room: Option<String>,
    failure: Option<Failure>,
    waiting: bool,
    password: String,
    needs_password: bool,
    focused: bool,
    /// Its machine was just allowed to do this.
    pub allowed: bool,
    /// Messages that did not reach it yet, for this state of the history.
    open: Option<(u64, usize)>,
}

/// Why an agent of this machine cannot go to a room.
pub fn why_not(machine: &MachineInfo, room: &RoomInfo) -> Option<String> {
    if let Some(owner) = people::other(machine) {
        return Some(format!("Only {owner} can move it"));
    }
    if room.is_shown {
        return Some("It is here now".into());
    }
    let is_there = room.members.iter().any(|one| one.id == machine.id);
    let is_unknown = machine.is_this || room.members.is_empty();
    (!is_unknown && !is_there).then(|| format!("{} is not in this room", machine.name))
}

impl MoveSheet {
    pub fn new(who: Option<Address>, room: Option<String>) -> Self {
        Self {
            who,
            room,
            failure: None,
            waiting: false,
            password: String::new(),
            needs_password: false,
            focused: false,
            allowed: false,
            open: None,
        }
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting
    }

    pub fn renamed(&mut self, renames: &Renames) {
        self.who = self.who.as_ref().map(|who| renames.address(who));
    }

    pub fn refused(&mut self, failure: Failure) {
        self.waiting = false;
        self.password.clear();
        // At first it is asked for in place of an error.
        let is_first = NEEDS_PASSWORD.contains(&failure.code.as_str()) && !self.needs_password;
        if is_first {
            self.needs_password = true;
            self.focused = false;
        } else {
            self.failure = Some(failure);
        }
    }

    fn choose(&mut self, who: Option<Address>, room: Option<String>) {
        *self = Self::new(who, room);
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let Some(who) = self.who.clone() else {
            return self.choose_agent(app, ui);
        };
        // It left while the sheet was open.
        let Some((machine, _)) = app.model.agent(&who) else {
            return Next::Close;
        };
        let machine = machine.clone();
        if let Some(owner) = people::other(&machine) {
            return not_yours(ui, &app.model.title(&who), owner);
        }
        let room = self.room.as_ref();
        let room = room.and_then(|id| app.rooms().iter().find(|room| room.id == *id));
        match room.cloned() {
            Some(room) => self.ask(app, ui, &who, &machine, &room),
            None => self.choose_room(app, ui, &who, &machine),
        }
    }

    fn choose_agent(&mut self, app: &App, ui: &mut Ui) -> Next {
        if super::whole_title(ui, "Which agent moves?") {
            return Next::Close;
        }
        let machines = app.model.status.iter().flat_map(|status| &status.machines);
        let own = machines.filter(|machine| !machine.is_foreign);
        let own = own.flat_map(|machine| machine.agents.iter().map(move |agent| (machine, agent)));
        let own: Vec<_> = own.collect();
        let mut chosen = None;
        scroll(ui, |ui| {
            if own.is_empty() {
                kit::note(ui, "No agent of yours is in this room.");
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            for (machine, agent) in &own {
                let who = names::address(machine, agent);
                let seen = look::agent_of(machine, agent);
                let named = app.model.named(&who);
                let name = format!("{}, {who}", named.title);
                let pressed = choice(ui, ("agent", &who), &name, None, |ui| {
                    kit::icon(ui, seen.icon, 18.0, seen.tone);
                    kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
                });
                focus_once(&mut self.focused, &pressed);
                if pressed.clicked() {
                    chosen = Some(who);
                }
            }
        });
        if chosen.is_some() {
            let room = self.room.take();
            self.choose(chosen, room);
        }
        cancel(ui)
    }

    fn choose_room(
        &mut self,
        app: &App,
        ui: &mut Ui,
        who: &Address,
        machine: &MachineInfo,
    ) -> Next {
        let title = format!("Move {} to which room?", app.model.title(who));
        if super::whole_title(ui, &title) {
            return Next::Close;
        }
        let others = app.rooms().iter().filter(|room| !room.is_shown);
        let others: Vec<_> = others.collect();
        let mut chosen = None;
        scroll(ui, |ui| {
            if others.is_empty() {
                let words =
                    "This machine is in no other room. Make or join one first, under Rooms.";
                kit::note(ui, words);
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            for room in &others {
                let why = why_not(machine, room);
                let mark = people::mark(room);
                let name = [Some(room.name.to_string()), mark.clone(), why.clone()];
                let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");
                let why = why.as_deref();
                let pressed = choice(ui, ("room", &room.id), &name, why, |ui| {
                    room_line(ui, room, mark.as_deref(), why);
                });
                if why.is_none() {
                    focus_once(&mut self.focused, &pressed);
                }
                if pressed.clicked() && why.is_none() {
                    chosen = Some(room.id.clone());
                }
            }
        });
        if chosen.is_some() {
            self.choose(Some(who.clone()), chosen);
        }
        cancel(ui)
    }

    fn ask(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        who: &Address,
        machine: &MachineInfo,
        room: &RoomInfo,
    ) -> Next {
        let title = format!("Move {} to {}?", app.model.title(who), room.name);
        if super::whole_title(ui, &title) {
            return Next::Close;
        }
        let failed = self.failure.as_ref();
        let is_closed = failed.is_some_and(|one| NEEDS_YES.contains(&one.code.as_str()));
        // Above the list, which can be longer than the window.
        if let Some(failure) = &self.failure {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                failure_lines(ui, failure);
            });
            let allow = Button::new("Allow it").icon(icons::HAND_PALM);
            if is_closed && ui.add(allow).clicked() {
                permit::open(app, &machine.name, Area::Control);
            }
        }
        let open = self.open_messages(app, who);
        let changes = changes::of(app, who, machine, room, open);
        let mut entered = false;
        scroll(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;
            way(app, ui, room);
            for change in &changes {
                change.show(ui);
            }
            kit::note(
                ui,
                "Its Claude session, its folder and the work in that session stay as they are.",
            );
            if self.needs_password {
                let field = Field::new(("move", "password"), "Murmur password").secret();
                let field = field.show(ui, &mut self.password);
                focus_once(&mut self.focused, &field);
                entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                let why = format!("{} wants it, because only you know it.", machine.name);
                kit::note(ui, why);
            }
        });
        if !machine.is_this {
            kit::line(ui, 20.0, |ui| {
                kit::icon(ui, icons::LAPTOP, theme::ICON, Tone::Plain);
                kit::note(ui, format!("This is done on {}.", machine.name));
            });
        }
        let why = why_not(machine, room);
        let blocked = app.model.blocked().or(why.as_deref());
        let blocked = blocked.or(self.waiting.then_some("Working on it"));
        let missing = self.needs_password && self.password.is_empty();
        let blocked = blocked.or(missing.then_some("Enter your murmur password first"));
        let word = match self.failure.is_some() && !is_closed {
            true => "Try again",
            false => "Move",
        };
        let has_others = app.rooms().len() > 2;
        let mut next = Next::Stay;
        let mut yes = entered || std::mem::take(&mut self.allowed);
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                yes |= ui
                    .add(Button::new(word).primary().blocked(blocked))
                    .clicked();
                if has_others && ui.add(Button::new("Another room")).clicked() {
                    self.choose(Some(who.clone()), None);
                }
                let later = ui.add(Button::new("Not now"));
                focus_once(&mut self.focused, &later);
                if later.clicked() {
                    next = Next::Close;
                }
            });
        });
        if yes && blocked.is_none() {
            let password = std::mem::take(&mut self.password);
            let password = Some(password).filter(|typed| !typed.is_empty());
            self.failure = None;
            self.waiting = true;
            app.move_agent(who, room, password.map(Secret));
        }
        next
    }

    /// How many messages did not reach it yet.
    fn open_messages(&mut self, app: &App, who: &Address) -> usize {
        let history = &app.model.history;
        if let Some((version, count)) = self.open
            && version == history.version
        {
            return count;
        }
        let count = changes::open_messages(app, who);
        self.open = Some((history.version, count));
        count
    }
}

/// Its Human decides. When murmur can ask them, this is the place for it.
fn not_yours(ui: &mut Ui, title: &str, owner: &str) -> Next {
    if super::whole_title(ui, &format!("{title} belongs to {owner}")) {
        return Next::Close;
    }
    let words = format!(
        "Only {owner} can move this agent. Write to {owner} if you want it in another room."
    );
    kit::note(ui, words);
    cancel(ui)
}

fn cancel(ui: &mut Ui) -> Next {
    let pressed = kit::controls(ui, |ui| {
        kit::right(ui, |ui| ui.add(Button::new("Cancel")).clicked())
    });
    match pressed {
        true => Next::Close,
        false => Next::Stay,
    }
}

/// What scrolls, with room below for the buttons.
fn scroll(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let below = 2.0 * theme::control(ui) + 24.0;
    ScrollArea::vertical()
        .max_height((ui.available_height() - below).max(80.0))
        .auto_shrink([false, true])
        .show(ui, contents);
}

fn choice(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    blocked: Option<&str>,
    contents: impl FnOnce(&mut Ui),
) -> eframe::egui::Response {
    let row = CardRow {
        id: Id::unique(("move", id)),
        height: 32.0,
        name,
        blocked,
    };
    row.show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if blocked.is_some() {
            ui.set_opacity(0.7);
        }
        kit::right(ui, |ui| {
            if blocked.is_none() {
                kit::leads(ui);
            }
            let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
            ui.with_layout(across, contents);
        });
    })
}

fn room_line(ui: &mut Ui, room: &RoomInfo, mark: Option<&str>, why: Option<&str>) {
    let p = Palette::of(ui);
    let color = if mark.is_some() { p.guest } else { p.soft };
    kit::icon_in(ui, icons::STACK, theme::ICON_LIST, color);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(((ui.available_height() - 38.0) / 2.0).max(0.0));
        kit::line(ui, 20.0, |ui| {
            kit::text(ui, room.name.as_str(), theme::medium(theme::BODY), None);
            if let Some(mark) = mark {
                kit::text_in(ui, mark, theme::regular(theme::SMALL), p.guest);
            }
        });
        let online = all_rooms::machines(room.machines, room.online);
        let about = why.map_or(online, ToOwned::to_owned);
        let small = theme::regular(theme::SMALL);
        kit::text_in(ui, about, small, p.soft);
    });
}

/// From which room to which one.
fn way(app: &App, ui: &mut Ui, room: &RoomInfo) {
    let p = Palette::of(ui);
    let body = theme::regular(theme::BODY);
    kit::line(ui, 20.0, |ui| {
        kit::icon(ui, icons::STACK, 18.0, Tone::Plain);
        let from = app.room_called(&app.here());
        kit::text(ui, from, body.clone(), Some(Tone::Plain));
        kit::text(ui, "→", body, None);
        let mark = people::mark(room);
        let color = if mark.is_some() { p.guest } else { p.soft };
        kit::icon_in(ui, icons::STACK, 18.0, color);
        kit::text(ui, room.name.as_str(), theme::bold(theme::BODY), None);
        if let Some(mark) = mark {
            kit::text_in(ui, mark, theme::regular(theme::SMALL), p.guest);
        }
    });
}
