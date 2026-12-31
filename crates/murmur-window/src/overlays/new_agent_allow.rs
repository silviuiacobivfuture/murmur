//! The yes for one more folder on a machine that starts agents already.

use eframe::egui::Ui;
use murmur_proto::{Area, ControlAsk, MachineInfo, Request, Secret, StartFolders, StartPlace};

use super::{
    new_agent::{Does, Main, NewAgent},
    new_agent_form::checked_line,
};
use crate::{
    app::App,
    kit::{self, Button, Checked, segmented},
    starting::Starting,
};

/// The name of its field, which keeps nothing that was typed.
pub(super) const SECRET: &str = "start password";

pub struct Allow {
    pub folder: String,
    any: bool,
    password: String,
    /// The machine wants the password of the room as well.
    asks: bool,
}

impl Allow {
    pub fn refused(&mut self, code: &str) {
        self.asks |= matches!(code, "proof.password" | "proof.paused");
    }

    fn folders(&self, place: &StartPlace) -> StartFolders {
        let mut folders = place.folders.clone();
        folders.any |= self.any;
        folders.list.push(self.folder.clone());
        folders
    }

    /// In the words of the machine, for all but the folder.
    fn terms(&self, place: &StartPlace) -> Vec<String> {
        if self.any {
            return place.terms_any.clone();
        }
        let mut terms = place.terms.clone();
        if let Some(second) = terms.get_mut(1) {
            let all = self.folders(place).list.join(", ");
            *second = format!("Agents can also start in {all}, and in everything inside.");
        }
        terms
    }
}

impl NewAgent {
    pub(super) fn allow_folder(&mut self, folder: String) {
        self.failure = None;
        self.list = None;
        self.allow = Some(Allow {
            folder,
            any: false,
            password: String::new(),
            asks: false,
        });
    }

    pub(super) fn allow_parts(&mut self, ui: &mut Ui, machine: &MachineInfo) -> Option<Main> {
        let (place, allow) = (self.place.as_ref()?, self.allow.as_mut()?);
        let name = &machine.name;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            kit::heading(ui, "Allow this folder?");
            kit::note(
                ui,
                format!(
                    "Agents on {name} cannot start in it yet. You can take your yes back in \
                     Machines."
                ),
            );
        });
        let options = [(false, "Only this one"), (true, "Any folder")];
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
        let lacks = allow.asks && allow.password.is_empty();
        let busy = self.waiting.is_some().then(|| format!("Asking {name}"));
        let why_not = busy.or(lacks.then(|| "Type your murmur password".into()));
        if ui.add(Button::new("Back to the folders")).clicked() {
            self.allow = None;
            self.failure = None;
        }
        Some(Main {
            why_not,
            ..Main::new("Allow", Does::Allow)
        })
    }

    pub(super) fn say_yes(&mut self, app: &mut App) {
        let (Some(place), Some(allow)) = (&self.place, &mut self.allow) else {
            return;
        };
        let folders = allow.folders(place);
        // What was typed is gone from here, whatever comes back.
        let password = Secret(std::mem::take(&mut allow.password));
        let ask = ControlAsk::Permit {
            machine: self.machine.clone(),
            allowed: true,
            parts: vec![Area::Starts],
            folders: Some(folders),
            password: (!password.0.is_empty()).then_some(password),
        };
        self.failure = None;
        let starting = Starting::Allow(self.machine.clone());
        let is_out = app.act(starting.clone().into(), Request::Control(ask));
        self.waiting = is_out.then_some(starting);
    }
}
