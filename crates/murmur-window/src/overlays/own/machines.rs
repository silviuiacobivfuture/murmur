//! A machine that leaves the Human, and this one that comes to them.

use eframe::egui::{Id, Ui};
use murmur_core::{Label, NameCheck, NameProblem, Named};
use murmur_proto::{FoundHuman, LoginAsk, Request, Secret};

use super::{
    super::{Next, address::through, focus_once, room::What as Edit},
    OwnSheet, Ready, What,
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked, Refused, Row},
    own::{self, Own},
    text,
    theme::{self, Tone},
};

fn names(machines: &[Label]) -> String {
    let names: Vec<_> = machines.iter().map(|name| name.as_str()).collect();
    names.join(", ")
}

/// After it: the password is the next question, if somebody else has the machine.
pub(in crate::overlays) fn gone(
    app: &mut App,
    ui: &mut Ui,
    machine: &Label,
    missed: &[Label],
) -> Next {
    kit::badge(
        ui,
        icons::CHECK_CIRCLE,
        &format!("{machine} left all your machines and rooms"),
        Tone::Good,
    );
    for room in missed {
        kit::note(
            ui,
            format!(
                "In the room {room} a machine has the same name, and murmur does not know if it \
                 is this one. If it is, open that room and remove it there."
            ),
        );
    }
    kit::note(
        ui,
        format!(
            "If somebody else may have {machine}, change your password now. They can try to \
             guess the one of now, without limits."
        ),
    );
    let mut next = Next::Stay;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if ui
                .add(Button::new("Change the password").primary())
                .clicked()
            {
                app.edit_room(Edit::Password);
                next = Next::Close;
            }
            if ui.add(Button::new("Close")).clicked() {
                next = Next::Close;
            }
        });
    });
    next
}

impl OwnSheet {
    pub(super) fn goes(&mut self, ui: &mut Ui, machine: &Label) {
        kit::note(
            ui,
            format!(
                "{machine} leaves every room, and is not one of your machines any more. It keeps \
                 what it already received."
            ),
        );
        let field = self.secret(ui, ("password", "Murmur password"), None);
        focus_once(&mut self.focused, &field);
    }

    pub fn found(&mut self, humans: Vec<FoundHuman>, silent: usize) {
        (self.humans, self.silent, self.chosen) = (Some(humans), silent, 0);
    }

    /// This machine is one of theirs now. Its rooms are the next question.
    pub fn joined(&mut self) -> (Own, Request) {
        self.what = What::Rooms;
        (self.rooms, self.waiting, self.asked) = (None, false, true);
        self.wanted.clear();
        (Own::Rooms, Request::Login(LoginAsk::Rooms))
    }

    /// Whether this machine has a password that another one would replace.
    fn has_password(app: &App) -> bool {
        own::login(app.model.status.as_deref()).is_some_and(|login| login.has_password)
    }

    pub(super) fn join(&self, app: &App) -> Result<Ready, String> {
        let typed = self.address.trim();
        let chosen = self.humans.iter().flatten().nth(self.chosen);
        let through = match typed.is_empty() {
            true => chosen.map(|human| human.address),
            false => through(typed),
        };
        let through = through.ok_or("Choose a machine or type an address")?;
        let machine = NameCheck::new(Named::Machine).check(&self.machine);
        let machine = machine.map_err(|error| error.to_string())?;
        if Self::has_password(app) && self.current.is_empty() {
            return Err("Enter the password of this machine first".into());
        }
        if self.password.is_empty() {
            return Err("Enter the password of the other machines first".into());
        }
        let ask = LoginAsk::Join {
            through,
            machine,
            password: Secret(self.password.clone()),
            current: Some(self.current.clone())
                .filter(|current| !current.is_empty())
                .map(Secret),
        };
        Ok((Own::Join, ask))
    }

    pub(super) fn finds(&mut self, app: &mut App, ui: &mut Ui) {
        kit::note(
            ui,
            "This machine then takes your password from them, and can come into their rooms.",
        );
        self.offers(app, ui);
        let typed = self.address.trim();
        let wrong = (!typed.is_empty() && through(typed).is_none()).then(|| Refused {
            what: "This is no address".into(),
            why: "It looks like 100.64.0.7. `tailscale ip` on that machine shows it.".into(),
            instead: None,
        });
        Checked::new(("own", "address"), "Or the address of one of your machines")
            .hint("100.64.0.7")
            .refused(wrong.as_ref())
            .show(ui, &mut self.address);
        let refused = NameCheck::new(Named::Machine).check(&self.machine).err();
        let refused = refused.filter(|error| error.problem != NameProblem::Empty);
        let refused = refused.as_ref().map(Refused::from);
        Checked::new(("own", "machine"), "Name of this machine")
            .refused(refused.as_ref())
            .show(ui, &mut self.machine);
        if Self::has_password(app) {
            self.secret(ui, ("current", "Murmur password of this machine now"), None);
        }
        let label = "Murmur password of the other machines";
        self.secret(ui, ("password", label), None);
    }

    fn offers(&mut self, app: &mut App, ui: &mut Ui) {
        let Some(humans) = &self.humans else {
            kit::faint(ui, "Looking for your other machines");
            return;
        };
        if humans.is_empty() {
            kit::note(
                ui,
                "murmur found no other machine of yours. It must be on, have a password, and be \
                 in the same tailnet.",
            );
        }
        let mut chosen = None;
        for (index, human) in humans.iter().enumerate() {
            let machines = names(&human.machines);
            let line = Row {
                id: Id::unique(("found human", human.group)),
                height: theme::pressable(ui, 44.0),
                selected: self.address.trim().is_empty() && index == self.chosen,
                bleed: 0.0,
                name: &machines,
            };
            let pressed = kit::row(ui, &line, |ui| {
                kit::icon(ui, icons::DESKTOP, theme::ICON_LIST, Tone::Plain);
                kit::text(ui, machines.as_str(), theme::medium(theme::BODY), None);
            });
            if pressed.clicked() {
                chosen = Some(index);
            }
        }
        if self.silent > 0 {
            let count = text::plural(self.silent as u64, "computer", "computers");
            kit::note(ui, format!("{count} did not answer."));
        }
        if let Some(index) = chosen {
            self.chosen = index;
            self.address.clear();
        }
        let again = Button::new("Look again").icon(icons::ARROWS_CLOCKWISE);
        if ui.add(again.small()).clicked() {
            (self.humans, self.failure) = (None, None);
            self.look(app);
        }
    }
}
