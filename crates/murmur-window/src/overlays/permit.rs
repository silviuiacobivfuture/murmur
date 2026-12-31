//! The one yes for what the Human's other machines may do on a machine. It opens above
//! the dialog that needs it, and goes back there.

use eframe::egui::{Align, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{
    Area, ControlAsk, Failure, Permitted, Request, Secret, StartFolders, permit_terms,
};

use super::{Next, Overlay, new_agent_form::checked_line};
use crate::{
    app::App,
    kit::{self, Button, Checked, check},
    starting::Starting,
    theme,
};

/// The name of its field, which keeps nothing that was typed.
pub(super) const SECRET: &str = "permit password";

pub struct Permit {
    machine: Label,
    /// What it was opened for. This is always part of the yes.
    part: Area,
    parts: Vec<Area>,
    under: Option<Box<Overlay>>,
    password: String,
    /// The machine wants the password of the room as well.
    asks: bool,
    waiting: bool,
    failure: Option<Failure>,
}

/// Asks what other machines may do on this one, first of all this part.
pub fn open(app: &mut App, machine: &Label, part: Area) {
    let sheet = Permit {
        machine: machine.clone(),
        part,
        parts: Area::ALL.to_vec(),
        under: app.overlay.take().map(Box::new),
        password: String::new(),
        asks: false,
        waiting: false,
        failure: None,
    };
    app.overlay = Some(Overlay::Permit(sheet));
}

fn called(part: Area) -> &'static str {
    match part {
        Area::Control => "Change its settings",
        Area::Starts => "Start agents on it",
        Area::Ssh => "Open a terminal on it",
    }
}

impl Permit {
    pub fn refused(&mut self, failure: Failure) {
        self.waiting = false;
        self.asks |= matches!(failure.code.as_str(), "proof.password" | "proof.paused");
        self.failure = Some(failure);
    }

    /// Returns whether all of it is as the Human wants it.
    pub fn answered(&mut self, parts: Vec<Permitted>) -> bool {
        self.waiting = false;
        self.failure = parts.into_iter().find_map(|part| part.problem);
        self.failure.is_none()
    }

    /// Goes back to where it was opened.
    pub fn left(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let name = self.machine.to_string();
        if super::whole_title(ui, &format!("Open {name} to your machines?")) {
            return Next::Close;
        }
        let mut below = theme::control(ui) + 24.0;
        if self.failure.is_some() {
            below += 110.0;
        }
        ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| self.parts(ui));
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let lacks = if self.waiting {
            Some("Waiting for its answer")
        } else {
            (self.asks && self.password.is_empty()).then_some("Type the room password")
        };
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let blocked = app.model.blocked().or(lacks);
                let allow = Button::new("Allow").primary().blocked(blocked);
                if ui.add(allow).clicked() {
                    self.allow(app);
                }
                if ui.add(Button::new("Not now")).clicked() {
                    next = Next::Close;
                }
            });
        });
        next
    }

    fn parts(&mut self, ui: &mut Ui) {
        let name = self.machine.to_string();
        kit::note(
            ui,
            "Your other machines and your phone can then do this there. Each use needs the PIN. \
             You can take it back in Machines.",
        );
        for part in Area::ALL {
            let mut is_on = self.parts.contains(&part);
            let is_needed = part == self.part;
            let changed = ui.add_enabled_ui(!is_needed, |ui| check(ui, &mut is_on, called(part)));
            if changed.inner.changed() {
                self.parts.retain(|one| *one != part);
                if is_on {
                    self.parts.push(part);
                }
            }
            if is_on {
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for term in permit_terms(&name, part, &StartFolders::default()) {
                        checked_line(ui, &term);
                    }
                });
            }
        }
        if self.asks {
            Checked::new(SECRET, "Room password")
                .help(Some(
                    "It shows that the PIN is really yours, and is not kept.",
                ))
                .secret()
                .show(ui, &mut self.password)
                .scroll_to_me(Some(Align::Center));
        }
    }

    fn allow(&mut self, app: &mut App) {
        // What was typed is gone from here, whatever comes back.
        let password = Secret(std::mem::take(&mut self.password));
        let ask = ControlAsk::Permit {
            machine: self.machine.clone(),
            allowed: true,
            parts: self.parts.clone(),
            folders: None,
            password: (!password.0.is_empty()).then_some(password),
        };
        self.failure = None;
        self.waiting = app.act(
            Starting::Permit(self.machine.clone()).into(),
            Request::Control(ask),
        );
    }
}
