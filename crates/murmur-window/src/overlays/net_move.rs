//! Moves a room to another net. First what it does, for each machine. Then the yes with the
//! password, which is held only while this is open, and how far it is.

use eframe::egui::{Id, Key, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{
    Failure, LoginAsk, MoveFate, MoveMachine, MovePreview, NetChange, Request, RoomMove, Secret,
};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Field},
    net_list::Netting,
    text,
    theme::{self, Tone},
};

pub struct MoveSheet {
    /// Its ID. `None` takes back the last move.
    room: Option<String>,
    net: Label,
    stay: Vec<Label>,
    preview: Option<MovePreview>,
    password: String,
    asked: Option<Netting>,
    failure: Option<Failure>,
    waiting: bool,
    is_started: bool,
    focused: bool,
}

/// The field whose earlier texts must be forgotten.
pub fn secrets() -> [Id; 1] {
    [Id::unique(("field", ("pin", "net move")))]
}

impl MoveSheet {
    pub fn new(room: String, net: Label) -> Self {
        Self {
            room: Some(room),
            ..Self::back(net)
        }
    }

    pub fn back(net: Label) -> Self {
        Self {
            room: None,
            net,
            stay: Vec::new(),
            preview: None,
            password: String::new(),
            asked: None,
            failure: None,
            waiting: false,
            is_started: false,
            focused: false,
        }
    }

    /// An answer for an earlier choice is not for this one.
    pub fn asked_for(&self, what: &Netting) -> bool {
        self.waiting && self.asked.as_ref() == Some(what)
    }

    pub fn refused(&mut self, failure: Failure) {
        // What was shown does not hold any more, so it is asked for again.
        if failure.code == "net.preview_old" {
            (self.preview, self.asked) = (None, None);
        }
        self.failure = Some(failure);
        (self.waiting, self.focused) = (false, false);
    }

    pub fn answered(&mut self, preview: MovePreview) {
        self.preview = Some(preview);
        (self.waiting, self.focused) = (false, false);
    }

    pub fn started(&mut self) {
        (self.waiting, self.is_started) = (false, true);
    }

    fn look(&mut self, app: &mut App) {
        let Some(room) = self.room.clone() else {
            return;
        };
        let asked = Netting::Preview(self.stay.clone());
        let ask = LoginAsk::NetPreview {
            room,
            net: self.net.clone(),
            stay: self.stay.clone(),
        };
        self.asked = Some(asked.clone());
        self.waiting = app.act(Action::Nets(asked), Request::Login(ask));
    }

    fn send(&mut self, app: &mut App) {
        let (asked, change) = match (&self.room, &self.preview) {
            (None, _) => (Netting::Back(self.net.clone()), NetChange::MoveBack),
            (Some(_), Some(preview)) => {
                let change = NetChange::MoveRoom {
                    room: preview.id.clone(),
                    net: self.net.clone(),
                    stay: self.stay.clone(),
                    mark: preview.mark.clone(),
                };
                (Netting::Move(self.net.clone()), change)
            }
            (Some(_), None) => return,
        };
        let password = Secret(std::mem::take(&mut self.password));
        self.failure = None;
        self.asked = Some(asked.clone());
        let request = Request::ChangeNets { change, password };
        self.waiting = app.act(Action::Nets(asked), request);
    }

    /// The first thing that is missing.
    fn missing(&self) -> Option<&str> {
        if self.waiting {
            return Some("Working on it");
        }
        if self.room.is_some() {
            let Some(preview) = &self.preview else {
                return Some("murmur does not know yet what it does");
            };
            if let Some(blocked) = &preview.blocked {
                return Some(&blocked.message);
            }
        }
        let is_empty = self.password.is_empty();
        is_empty.then_some("Enter your murmur password first")
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if self.is_started {
            app.look_at_nets(ui.ctx());
            let list = app.nets.list.as_ref();
            if let Some(moving) = list.and_then(|list| list.moving.as_ref()) {
                return ends(ui, moving);
            }
        }
        let (title, label) = match (&self.room, &self.preview) {
            (None, _) => (
                format!("Take the room back to {}?", self.net),
                "Take it back",
            ),
            (_, Some(preview)) => (
                format!("Move {} to {}?", preview.room, self.net),
                "Move room",
            ),
            _ => (format!("Move the room to {}?", self.net), "Move room"),
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        if self.room.is_some() && self.asked.is_none() {
            self.look(app);
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        let below = 32.0 + theme::control(ui);
        let mut left_out = None;
        ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                left_out = self.contents(ui);
            });
        if let Some(name) = left_out {
            match self.stay.iter().position(|one| *one == name) {
                Some(place) => drop(self.stay.remove(place)),
                None => self.stay.push(name),
            }
            self.failure = None;
            self.look(app);
        }
        let missing = self.missing().map(ToOwned::to_owned);
        let blocked = app.model.blocked().map(ToOwned::to_owned).or(missing);
        let blocked = blocked.as_deref();
        let (mut pressed, mut next, mut again) = (false, Next::Stay, false);
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let button = Button::new(label).primary().blocked(blocked);
                pressed = ui.add(button).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
                let has_none = self.room.is_some() && self.preview.is_none() && !self.waiting;
                again = has_none && ui.add(Button::new("Try again")).clicked();
            });
        });
        if again {
            self.failure = None;
            self.look(app);
        } else if (pressed || enter) && next == Next::Stay && blocked.is_none() {
            self.send(app);
        }
        next
    }

    /// Returns a machine that is to stay, or to come after all.
    fn contents(&mut self, ui: &mut Ui) -> Option<Label> {
        let mut chosen = None;
        match &self.preview {
            _ if self.room.is_none() => {
                kit::note(
                    ui,
                    "The machines that moved go back with the room. Their connections end for a \
                     moment.",
                );
            }
            None if self.waiting => {
                kit::note(ui, "Looking at your machines");
            }
            None => {}
            Some(preview) => {
                if let Some(from) = &preview.from {
                    kit::note(
                        ui,
                        format!("The room is on {from} now. Nothing changes before you say yes."),
                    );
                }
                for machine in &preview.machines {
                    let is_out = self.stay.contains(&machine.name);
                    if one(ui, machine, &self.net, is_out, self.waiting) {
                        chosen = Some(machine.name.clone());
                    }
                }
                for line in preview.warnings() {
                    kit::note(ui, line);
                }
                if let Some(blocked) = &preview.blocked {
                    super::failure_lines(ui, blocked);
                }
            }
        }
        let preview = self.preview.as_ref();
        let can_go = preview.is_some_and(|preview| preview.blocked.is_none());
        if self.room.is_none() || can_go {
            let field = Field::new(("pin", "net move"), "Murmur password").secret();
            let field = field.show(ui, &mut self.password);
            focus_once(&mut self.focused, &field);
        }
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        chosen
    }
}

fn names(names: &[Label]) -> String {
    let names: Vec<_> = names.iter().map(Label::as_str).collect();
    names.join(", ")
}

/// One machine of the preview. Returns whether the Human leaves it out, or takes it along.
fn one(ui: &mut Ui, machine: &MoveMachine, net: &Label, is_out: bool, waiting: bool) -> bool {
    let mut name = machine.name.to_string();
    if machine.is_this {
        name += " (this machine)";
    }
    if let Some(human) = &machine.human {
        name += &format!(" (of {human})");
    }
    let fate = machine.fate;
    let can_choose = !machine.is_this && (is_out || fate == MoveFate::Moves);
    let mut pressed = false;
    ui.horizontal_wrapped(|ui| {
        kit::text(ui, name, theme::medium(theme::BODY), None);
        let (glyph, tone) = match fate.comes() {
            true => (icons::CHECK_CIRCLE, Tone::Good),
            false => (icons::WARNING, Tone::Warn),
        };
        kit::badge(ui, glyph, fate.words(), tone);
        if can_choose {
            let (word, what) = match is_out {
                true => ("Take it along", format!("Take along {}", machine.name)),
                false => ("Leave it out", format!("Leave out {}", machine.name)),
            };
            let blocked = waiting.then_some("Working on it");
            let button = Button::new(word).named(&what).small().blocked(blocked);
            pressed = ui.add(button).clicked();
        }
    });
    let agents = match machine.agents.is_empty() {
        true => "No agents".to_owned(),
        false => format!("Agents: {}", names(&machine.agents)),
    };
    kit::note(ui, agents);
    if !machine.loses.is_empty() {
        let rooms = names(&machine.loses);
        kit::note(ui, format!("It cannot reach these rooms then: {rooms}"));
    }
    if let Some(at) = machine.seen {
        kit::note(ui, format!("Seen {}", text::when(at, text::now())));
    }
    if let Some(about) = fate.about(net) {
        kit::note(ui, about);
    }
    pressed
}

fn ends(ui: &mut Ui, moving: &RoomMove) -> Next {
    if super::title(ui, &moving.title()) {
        return Next::Close;
    }
    steps(ui, moving);
    match ui.add(Button::new("Close").primary()).clicked() {
        true => Next::Close,
        false => Next::Stay,
    }
}

/// How far each machine is.
pub fn steps(ui: &mut Ui, moving: &RoomMove) {
    for step in &moving.machines {
        ui.horizontal_wrapped(|ui| {
            kit::text(ui, step.name.as_str(), theme::medium(theme::BODY), None);
            kit::note(ui, text::clean(&step.state.words()));
        });
        if let Some(about) = step.state.about(&moving.to) {
            kit::note(ui, text::clean(&about));
        }
    }
    if !moving.is_over {
        kit::note(
            ui,
            "This can take two minutes. A machine that does not come goes back by itself.",
        );
    }
}
