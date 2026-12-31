//! The yes for starting agents on a machine, with what it means before the PIN.

use eframe::egui::Ui;
use murmur_proto::{MachineInfo, Secret, StartAsk, StartFolders, StartPlace};

use super::{
    new_agent::{Does, Main, NewAgent},
    new_agent_form::checked_line,
};
use crate::{
    app::App,
    kit::{self, Button, Checked, segmented},
    starting::Starting,
};

/// The names of its fields, which keep nothing that was typed.
pub(super) const SECRETS: [&str; 3] = ["start pin", "start before", "start password"];

/// What a machine wants besides the PIN.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asks {
    /// The PIN that counted when it was allowed.
    Before,
    Password,
}

#[derive(Default)]
pub struct Allow {
    /// One more folder. `None` allows the machine itself.
    pub folder: Option<String>,
    any: bool,
    pin: String,
    before: String,
    password: String,
    asks: Option<Asks>,
    focused: bool,
}

impl Allow {
    pub fn refused(&mut self, code: &str) {
        self.focused = false;
        self.asks = match code {
            "proof.paused" => Some(Asks::Before),
            "proof.password" => Some(Asks::Password),
            _ => self.asks,
        };
    }

    fn folders(&self, place: &StartPlace) -> Option<StartFolders> {
        let mut folders = place.folders.clone();
        folders.any |= self.any;
        match &self.folder {
            Some(folder) => folders.list.push(folder.clone()),
            None if !self.any => return None,
            None => {}
        }
        Some(folders)
    }

    /// In the words of the machine, for all but the folder.
    fn terms(&self, place: &StartPlace) -> Vec<String> {
        if self.any {
            return place.terms_any.clone();
        }
        let mut terms = place.terms.clone();
        if let Some(folders) = self.folder.as_ref().and_then(|_| self.folders(place))
            && let Some(second) = terms.get_mut(1)
        {
            let all = folders.list.join(", ");
            *second = format!("Agents can also start in {all}, and in everything inside.");
        }
        terms
    }

    fn lacks(&self) -> Option<&'static str> {
        if self.pin.is_empty() {
            return Some("Type the PIN first");
        }
        match self.asks {
            Some(Asks::Before) if self.before.is_empty() && self.password.is_empty() => {
                Some("Type the PIN from before, or the room password")
            }
            Some(Asks::Password) if self.password.is_empty() => Some("Type the room password"),
            _ => None,
        }
    }
}

impl NewAgent {
    pub(super) fn allow_folder(&mut self, folder: Option<String>) {
        self.failure = None;
        self.list = None;
        self.allow = Some(Allow {
            folder,
            ..Allow::default()
        });
    }

    pub(super) fn allow_parts(&mut self, ui: &mut Ui, machine: &MachineInfo) -> Option<Main> {
        let (place, allow) = (self.place.as_ref()?, self.allow.as_mut()?);
        let name = &machine.name;
        let title = match &allow.folder {
            Some(_) => "Allow this folder?".into(),
            None => format!("Allow agents on {name}?"),
        };
        let about = if place.is_paused {
            "You allowed it before, and the PIN changed since. So it needs your yes again.".into()
        } else if allow.folder.is_some() {
            format!(
                "Agents on {name} cannot start in it yet. You can take your yes back in Machines."
            )
        } else {
            format!(
                "{name} does not start agents yet. One yes is enough, and you can take it back \
                 in Machines."
            )
        };
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            kit::heading(ui, &title);
            kit::note(ui, about);
        });
        if allow.folder.is_none() {
            let options = [(false, "Where agents worked"), (true, "Any folder")];
            let chosen = ui
                .scope(|ui| segmented(ui, &options, Some(allow.any)))
                .inner;
            allow.any = chosen.unwrap_or(allow.any);
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for term in allow.terms(place) {
                checked_line(ui, &term);
            }
        });
        let pin = Checked::new(SECRETS[0], "PIN of this room")
            .help(Some("It goes with your yes, and is not kept."))
            .secret()
            .show(ui, &mut allow.pin);
        if !allow.focused {
            allow.focused = true;
            pin.request_focus();
            pin.scroll_to_me(Some(eframe::egui::Align::Center));
        }
        if allow.asks == Some(Asks::Before) {
            Checked::new(SECRETS[1], "PIN from before")
                .secret()
                .show(ui, &mut allow.before);
        }
        if let Some(asks) = allow.asks {
            let label = match asks {
                Asks::Before => "Or the room password",
                Asks::Password => "Room password",
            };
            Checked::new(SECRETS[2], label)
                .secret()
                .show(ui, &mut allow.password);
        }
        let busy = self.waiting.is_some().then(|| format!("Asking {name}"));
        let why_not = busy.or(allow.lacks().map(Into::into));
        let is_folder = allow.folder.is_some();
        if is_folder && ui.add(Button::new("Back to the folders")).clicked() {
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
        let mut take = |text: fn(&mut Allow) -> &mut String| Secret(std::mem::take(text(allow)));
        let pin = take(|allow| &mut allow.pin);
        let before = take(|allow| &mut allow.before);
        let password = take(|allow| &mut allow.password);
        let given = |secret: Secret| (!secret.0.is_empty()).then_some(secret);
        let ask = StartAsk::Allow {
            machine: self.machine.clone(),
            allowed: true,
            folders,
            pin,
            before: given(before),
            password: given(password),
        };
        self.send(app, Starting::Allow(self.machine.clone()), ask);
    }
}
