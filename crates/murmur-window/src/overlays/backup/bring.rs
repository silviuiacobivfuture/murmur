//! Brings a backup back: first its file and password, then what it would do, and then the
//! yes of the Human.

use eframe::egui::Ui;
use murmur_core::{Label, NameCheck, NameProblem, Named};
use murmur_proto::{BackupAsk, RestoreHow, RestorePreview, Secret, StillThere, names_of};

use super::{BackupSheet, Ready, path};
use crate::{
    app::App,
    backup::Backing,
    kit::{self, Checked, Refused},
    overlays::{address, focus_once},
    text,
    views::backup::told,
};

const NO_ADDRESS: &str = "This is no address";
const NO_PASSWORD: &str = "Enter the password of the other machines first";

/// Through which machine this one comes back, if it does.
fn way(preview: &RestorePreview, are_lost: Option<bool>) -> Option<&StillThere> {
    preview.there.as_ref().filter(|_| are_lost != Some(true))
}

impl BackupSheet {
    fn backup_secret(&self) -> Result<Secret, String> {
        match self.secret.is_empty() {
            true => Err("Enter the password of the backup first".into()),
            false => Ok(Secret(self.secret.clone())),
        }
    }

    pub(super) fn check_restore(&self) -> Result<Ready, String> {
        if self.file.trim().is_empty() {
            return Err("Type where the backup is".into());
        }
        let file = path(&self.file)?;
        let secret = self.backup_secret()?;
        let Some(preview) = &self.preview else {
            return Ok((Backing::Look, BackupAsk::Look { file, secret }));
        };
        let how = self.how(preview)?;
        let machine = NameCheck::new(Named::Machine).check(&self.machine);
        let machine = machine.map_err(|error| error.to_string())?;
        let password = match preview.has_password {
            true => Some(self.murmur()?),
            false => None,
        };
        let ask = BackupAsk::Restore {
            file,
            secret,
            machine,
            how,
            password,
        };
        Ok((Backing::Restore, ask))
    }

    /// What was typed counts more than what murmur found.
    fn is_typed(&self) -> bool {
        self.are_lost != Some(true) && !self.address.trim().is_empty()
    }

    fn how(&self, preview: &RestorePreview) -> Result<RestoreHow, String> {
        if self.is_typed() {
            let through = address::through(&self.address).ok_or(NO_ADDRESS)?;
            if self.others.is_empty() {
                return Err(NO_PASSWORD.into());
            }
            return Ok(RestoreHow::Through {
                through,
                password: Secret(self.others.clone()),
            });
        }
        let Some(there) = &preview.there else {
            return Ok(RestoreHow::Alone { lost: Vec::new() });
        };
        match self.are_lost {
            None => Err("Choose what the other machines are first".into()),
            Some(true) => {
                let missing = there.machines.iter().find(|it| !self.named.contains(*it));
                match missing {
                    Some(name) => Err(format!("Confirm first that {name} is lost")),
                    None => Ok(RestoreHow::Alone {
                        lost: there.machines.clone(),
                    }),
                }
            }
            Some(false) if self.others.is_empty() => Err(NO_PASSWORD.into()),
            Some(false) => Ok(RestoreHow::Through {
                through: there.address,
                password: Secret(self.others.clone()),
            }),
        }
    }

    pub(super) fn reads(&mut self, app: &App, ui: &mut Ui) {
        kit::note(
            ui,
            "First murmur shows what is in the backup and what it changes. Nothing changes \
             before you say yes.",
        );
        let own = app.this_machine_name();
        let label = format!("Path of the backup on {own}");
        self.place(ui, &label, "~/desk.murmur-backup");
        let field = self.secret(ui, ("secret", "Password of the backup"), None);
        if !self.file.is_empty() {
            focus_once(&mut self.focused, &field);
        }
    }

    pub(super) fn brings(&mut self, ui: &mut Ui) {
        let Some(preview) = self.preview.clone() else {
            return;
        };
        let through = self.is_typed() || way(&preview, self.are_lost).is_some();
        self.is_alone = !through;
        told(ui, preview.words(text::FORMS, through));
        if let Some(there) = &preview.there {
            self.still_there(ui, &there.machines);
        }
        if self.are_lost != Some(true) {
            let is_wrong = self.is_typed() && address::through(&self.address).is_none();
            let refused = is_wrong.then(|| Refused {
                what: NO_ADDRESS.into(),
                why: "It looks like 100.64.0.7".into(),
                instead: None,
            });
            Checked::new(("backup", "address"), "Address of one of your machines")
                .hint("100.64.0.7")
                .help(Some(
                    "Only to log in through a machine that murmur did not find. You can leave it \
                     empty.",
                ))
                .refused(refused.as_ref())
                .show(ui, &mut self.address);
        }
        let refused = NameCheck::new(Named::Machine).check(&self.machine).err();
        let refused = refused.filter(|error| error.problem != NameProblem::Empty);
        let refused = refused.as_ref().map(Refused::from);
        Checked::new(("backup", "machine"), "Name of this machine")
            .refused(refused.as_ref())
            .show(ui, &mut self.machine);
        if preview.has_password {
            kit::note(
                ui,
                "murmur makes a backup of this machine first. It gets the same password.",
            );
            self.secret(ui, ("password", "Murmur password of this machine"), None);
        }
        if self.are_lost == Some(false) || self.is_typed() {
            let label = "Murmur password of the other machines";
            self.secret(ui, ("others", label), None);
        }
    }

    /// Another machine has all that is newer, so to log in there is the usual way.
    fn still_there(&mut self, ui: &mut Ui, machines: &[Label]) {
        let names = names_of(machines);
        kit::note(
            ui,
            format!("Some of your machines answer: {names}. What do you want?"),
        );
        kit::controls(ui, |ui| {
            let options = [(false, "Log in through them"), (true, "They are lost")];
            if let Some(are_lost) = kit::segmented(ui, &options, self.are_lost) {
                self.are_lost = Some(are_lost);
            }
        });
        match self.are_lost {
            Some(false) => {
                kit::note(
                    ui,
                    "This machine gets the rooms from there, with all that is newer.",
                );
            }
            Some(true) => {
                kit::note(
                    ui,
                    "The rooms go on here without them. Each of these machines leaves your \
                     rooms.",
                );
                for name in machines {
                    let mut is_named = self.named.contains(name);
                    if kit::check(ui, &mut is_named, &format!("{name} is lost")).changed() {
                        match is_named {
                            true => self.named.insert(name.clone()),
                            false => self.named.remove(name),
                        };
                    }
                }
            }
            None => {}
        }
    }
}
