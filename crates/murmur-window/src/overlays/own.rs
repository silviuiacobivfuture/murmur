//! What needs the murmur password itself: a machine that goes, one that comes, its rooms,
//! and a forgotten password. What is typed is held only while this is open.

mod machines;
mod rooms;

pub(super) use self::machines::gone;

use std::collections::BTreeSet;

use eframe::egui::{Id, Key, Response, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{Failure, FoundHuman, LoginAsk, Request, RoomThere, Secret, Status};

use super::{Next, focus_once, room::SHORTEST};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button, Checked, Refused},
    own::Own,
    theme,
};

#[derive(Clone, PartialEq, Eq)]
pub enum What {
    /// Out of every room, and no machine of the Human any more.
    Remove(Label),
    Forgot,
    /// Makes this machine one of the Human's.
    Find,
    /// The rooms of this machine.
    Rooms,
}

pub struct OwnSheet {
    what: What,
    password: String,
    /// The one of this machine, which another one replaces.
    current: String,
    repeated: String,
    machine: String,
    /// `None` while murmur looks for them.
    humans: Option<Vec<FoundHuman>>,
    silent: usize,
    chosen: usize,
    address: String,
    rooms: Option<Vec<RoomThere>>,
    wanted: BTreeSet<[u8; 16]>,
    /// This machine went into some.
    has_entered: bool,
    /// The machine is gone, and in these rooms murmur is not sure.
    missed: Option<Vec<Label>>,
    asked: bool,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

/// The fields whose earlier texts must be forgotten.
pub fn secrets() -> [Id; 3] {
    ["current", "password", "repeated"]
        .map(|name| Id::unique(("field", Id::unique(("checked", ("own", name))))))
}

/// What would be sent.
type Ready = (Own, LoginAsk);

fn plain(what: &str) -> Refused {
    Refused {
        what: what.into(),
        why: String::new(),
        instead: None,
    }
}

impl OwnSheet {
    pub fn new(what: What, status: Option<&Status>) -> Self {
        let mut machines = status.into_iter().flat_map(|status| &status.machines);
        let this = machines.find(|machine| machine.is_this);
        Self {
            what,
            password: String::new(),
            current: String::new(),
            repeated: String::new(),
            machine: this.map_or_else(String::new, |this| this.name.to_string()),
            humans: None,
            silent: 0,
            chosen: 0,
            address: String::new(),
            rooms: None,
            wanted: BTreeSet::new(),
            has_entered: false,
            missed: None,
            asked: false,
            failure: None,
            waiting: false,
            focused: false,
        }
    }

    pub fn refused(&mut self, own: &Own, failure: Failure) {
        match own {
            Own::Find => self.humans = Some(Vec::new()),
            Own::Rooms => self.rooms = Some(Vec::new()),
            _ => {}
        }
        self.password.clear();
        self.failure = Some(failure);
        (self.waiting, self.focused) = (false, false);
    }

    pub fn removed(&mut self, missed: Vec<Label>) {
        self.missed = Some(missed);
        self.waiting = false;
    }

    fn title(&self) -> (String, &'static str) {
        match &self.what {
            What::Remove(machine) if self.missed.is_some() => (format!("{machine} is removed"), ""),
            What::Remove(machine) => (format!("Remove {machine} everywhere?"), "Remove everywhere"),
            What::Forgot => ("Choose a new password".into(), "Choose"),
            What::Find => ("Join your other machines".into(), "Join"),
            What::Rooms => ("Rooms on this machine".into(), "Come in"),
        }
    }

    /// What would be sent, or the first thing that is wrong or missing.
    fn check(&self, app: &App) -> Result<Ready, String> {
        if self.waiting {
            return Err("Working on it".into());
        }
        let password = || match self.password.is_empty() {
            true => Err("Enter your murmur password first".to_owned()),
            false => Ok(Secret(self.password.clone())),
        };
        match &self.what {
            What::Remove(machine) => {
                let ask = LoginAsk::Remove {
                    machine: machine.clone(),
                    password: password()?,
                };
                Ok((Own::Remove(machine.clone()), ask))
            }
            What::Forgot => {
                if self.password.chars().count() < SHORTEST {
                    return Err(format!("At least {SHORTEST} characters"));
                }
                if self.password != self.repeated {
                    return Err("The two passwords differ".into());
                }
                Ok((Own::Forgot, LoginAsk::Forgot { new: password()? }))
            }
            What::Find => self.join(app),
            What::Rooms => {
                if self.wanted.is_empty() {
                    return Err("Choose a room first".into());
                }
                let ask = LoginAsk::Enter {
                    rooms: self.wanted.iter().copied().collect(),
                    password: password()?,
                };
                Ok((Own::Enter, ask))
            }
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, label) = self.title();
        if super::title(ui, &title) {
            return Next::Close;
        }
        if let (What::Remove(machine), Some(missed)) = (&self.what, &self.missed) {
            return machines::gone(app, ui, machine, missed);
        }
        if !std::mem::replace(&mut self.asked, true) {
            self.look(app);
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        let below = 32.0 + theme::control(ui);
        ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                match self.what.clone() {
                    What::Remove(machine) => self.goes(ui, &machine),
                    What::Forgot => self.forgets(ui),
                    What::Find => self.finds(app, ui),
                    What::Rooms => self.chooses(app, ui),
                }
                if let Some(failure) = &self.failure {
                    super::failure_lines(ui, failure);
                }
                if self.waiting {
                    kit::faint(ui, "This can take half a minute");
                }
            });
        // Nothing is left to choose.
        if self.what == What::Rooms && !self.has_open() {
            return match ui.add(Button::new("Done").primary()).clicked() {
                true => Next::Close,
                false => Next::Stay,
            };
        }
        let checked = self.check(app);
        let missing = checked.as_ref().err().map(String::as_str);
        let blocked = app.model.blocked().or(missing);
        let mut pressed = false;
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let button = Button::new(label).blocked(blocked);
                let button = match self.what {
                    What::Remove(_) => button.danger(),
                    _ => button.primary(),
                };
                pressed = ui.add(button).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
            });
        });
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Ok((own, ask)) = checked
        {
            self.failure = None;
            self.repeated.clear();
            self.current.clear();
            // The rooms are chosen with the same password, right after it was shown.
            if self.what != What::Find {
                self.password.clear();
            }
            self.waiting = app.act(Action::Own(own), Request::Login(ask));
        }
        next
    }

    fn look(&mut self, app: &mut App) {
        let (own, ask) = match self.what {
            What::Find => (Own::Find, LoginAsk::Find),
            What::Rooms => (Own::Rooms, LoginAsk::Rooms),
            _ => return,
        };
        app.act(Action::Own(own), Request::Login(ask));
    }

    fn secret(
        &mut self,
        ui: &mut Ui,
        (name, label): (&str, &str),
        wrong: Option<&str>,
    ) -> Response {
        let refused = wrong.map(plain);
        let typed = match name {
            "current" => &mut self.current,
            "repeated" => &mut self.repeated,
            _ => &mut self.password,
        };
        Checked::new(("own", name), label)
            .refused(refused.as_ref())
            .secret()
            .show(ui, typed)
    }

    fn forgets(&mut self, ui: &mut Ui) {
        kit::note(
            ui,
            "It counts after 24 hours, and all your machines show that it waits. Until then you \
             can stop it on each of them. So nobody who sits here for a minute can take murmur \
             from you.",
        );
        let count = self.password.chars().count();
        let short = format!("At least {SHORTEST} characters");
        let is_short = count > 0 && count < SHORTEST;
        let field = self.secret(
            ui,
            ("password", "New murmur password"),
            is_short.then_some(&short),
        );
        focus_once(&mut self.focused, &field);
        let differ = !self.repeated.is_empty() && self.repeated != self.password;
        let differ = differ.then_some("The two passwords differ");
        self.secret(ui, ("repeated", "The same again"), differ);
        kit::note(
            ui,
            "Leave murmur running until then, on this machine at least.",
        );
    }
}
