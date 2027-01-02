//! The yes that a start needs first, for the machine or for one more folder. What it opens
//! is said before the button, which allows it and starts.

use eframe::egui::Ui;
use murmur_proto::{Area, ControlAsk, MachineInfo, Request, Secret, StartFolders, StartPlace};

use super::{new_agent::NewAgent, new_agent_form::checked_line};
use crate::{
    app::App,
    kit::{self, Checked, segmented},
    starting::Starting,
};

/// The name of its field, which keeps nothing that was typed.
pub(super) const SECRET: &str = "start password";

#[derive(Default)]
pub struct Allow {
    /// The folder that is not allowed yet.
    pub folder: Option<String>,
    any: bool,
    password: String,
    /// The machine wants the password of the room as well.
    asks: bool,
    /// What was asked for, to start only that.
    asked: Option<(Option<String>, StartFolders)>,
}

pub(super) fn is_closed(place: &StartPlace) -> bool {
    !place.allowed || place.is_paused
}

/// It says its folders only to somebody who proved to be its Human.
pub(super) fn is_shown(place: &StartPlace) -> bool {
    !is_closed(place) || !place.home.is_empty()
}

impl Allow {
    pub fn of(folder: Option<String>) -> Self {
        Self {
            folder,
            ..Self::default()
        }
    }

    pub fn refused(&mut self, code: &str) {
        self.asked = None;
        self.asks |= matches!(
            code,
            "proof.password" | "proof.paused" | "proof.wrong_password"
        );
    }

    pub fn asks_secret(&self) -> bool {
        self.asks
    }

    pub fn lacks_password(&self) -> bool {
        self.asks && self.password.is_empty()
    }

    fn folders(&self, place: &StartPlace) -> StartFolders {
        let mut folders = place.folders.clone();
        folders.any |= self.any;
        folders.list.extend(self.folder.clone());
        folders
    }

    /// In the words of the machine, for all but the folder.
    fn terms(&self, place: &StartPlace) -> Vec<String> {
        if self.any {
            return place.terms_any.clone();
        }
        let mut terms = place.terms.clone();
        if let Some(second) = terms.get_mut(1).filter(|_| self.folder.is_some()) {
            let all = self.folders(place).list.join(", ");
            *second = match is_closed(place) {
                true => format!(
                    "Agents can start in {all}, in everything inside, and where your agents \
                     worked before."
                ),
                false => format!("Agents can also start in {all}, and in everything inside."),
            };
        }
        terms
    }
}

impl NewAgent {
    /// Whether a start needs a yes first.
    pub(super) fn needs_yes(&self) -> bool {
        self.allow.folder.is_some() || self.place.as_ref().is_some_and(is_closed)
    }

    pub(super) fn yes_part(&mut self, ui: &mut Ui, machine: &MachineInfo) {
        let (Some(place), allow) = (&self.place, &mut self.allow) else {
            return;
        };
        let name = &machine.name;
        let is_new = is_closed(place);
        let title = match is_new {
            true => format!("Allow starts on {name}?"),
            false => "Allow this folder?".into(),
        };
        let about = match (place.is_paused, is_new) {
            (true, _) => "You allowed it before, and the PIN changed since.".into(),
            (_, true) => format!("{name} does not start agents yet. One yes is enough."),
            _ => format!("Agents on {name} cannot start in it yet."),
        };
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            kit::heading(ui, &title);
            kit::note(
                ui,
                format!("{about} You can take your yes back in Machines."),
            );
        });
        let here = match allow.folder {
            Some(_) => "Only this one",
            None => "Where they worked before",
        };
        let options = [(false, here), (true, "Any folder")];
        let chosen = ui.scope(|ui| segmented(ui, &options, Some(allow.any)));
        allow.any = chosen.inner.unwrap_or(allow.any);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for term in allow.terms(place) {
                checked_line(ui, &term);
            }
        });
        if allow.asks {
            Checked::new(SECRET, "Murmur password")
                .help(Some("It goes with your yes, and is not kept."))
                .secret()
                .show(ui, &mut allow.password);
        }
    }

    pub(super) fn say_yes(&mut self, app: &mut App) {
        let (Some(place), allow) = (&self.place, &mut self.allow) else {
            return;
        };
        let folders = allow.folders(place);
        // What was typed is gone from here, whatever comes back.
        let password = Secret(std::mem::take(&mut allow.password));
        let ask = ControlAsk::Permit {
            machine: self.machine.clone(),
            allowed: true,
            parts: vec![Area::Starts],
            folders: (folders != StartFolders::default()).then(|| folders.clone()),
            password: (!password.0.is_empty()).then_some(password),
        };
        allow.asked = Some((allow.folder.clone(), folders));
        self.failure = None;
        let starting = Starting::Allow(self.machine.clone());
        let is_out = app.act(starting.clone().into(), Request::Control(ask));
        self.waiting = is_out.then_some(starting);
    }

    /// The machine said yes, so what was asked for starts.
    pub(super) fn allowed(&mut self, app: &mut App) {
        let (Some(place), Some((folder, folders))) = (&mut self.place, self.allow.asked.take())
        else {
            return;
        };
        // Another folder was chosen meanwhile.
        if folder != self.allow.folder {
            self.place = None;
            return;
        }
        for one in &mut place.recent {
            one.allowed |= folders.any || folders.list.contains(&one.path);
        }
        (place.allowed, place.is_paused, place.folders) = (true, false, folders);
        self.allow = Allow::default();
        self.start(app);
    }
}
