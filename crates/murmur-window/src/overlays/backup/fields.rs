//! The fields for a new backup, for the automatic ones, and for a machine that is lost.

use eframe::egui::{Response, Ui};
use murmur_core::Label;
use murmur_proto::{AutoBackup, BackupAsk, Secret};

use super::{BackupSheet, Ready, What, path};
use crate::{
    app::App,
    backup::Backing,
    kit::{self, Checked, Refused},
    overlays::{focus_once, room::SHORTEST},
    text,
    views::backup::told,
};

fn plain(what: &str) -> Refused {
    Refused {
        what: what.into(),
        why: String::new(),
        instead: None,
    }
}

impl BackupSheet {
    /// What would be sent, or the first thing that is wrong or missing.
    pub(super) fn check(&self) -> Result<Ready, String> {
        match &self.what {
            What::Make => {
                let file = match self.file.trim().is_empty() {
                    true => None,
                    false => Some(path(&self.file)?),
                };
                let ask = BackupAsk::Make {
                    file,
                    secret: self.new_secret()?,
                    files: self.files,
                    password: self.murmur()?,
                };
                Ok((Backing::Make, ask))
            }
            What::Auto => {
                let folder = match self.file.trim().is_empty() {
                    true => None,
                    false => Some(path(&self.file)?),
                };
                let secret = match self.is_on && self.renews {
                    true => Some(self.new_secret()?),
                    false => None,
                };
                let settings = AutoBackup {
                    on: self.is_on,
                    folder,
                    copies: self.copies,
                    files: self.files,
                };
                let ask = BackupAsk::Auto {
                    settings,
                    secret,
                    password: self.murmur()?,
                };
                Ok((Backing::Auto, ask))
            }
            What::Restore => self.check_restore(),
            What::Lost(machine) => {
                if self.found.is_none() {
                    return Err("murmur does not know yet what that means".into());
                }
                let ask = BackupAsk::Lost {
                    machine: machine.clone(),
                    password: self.murmur()?,
                };
                Ok((Backing::Lost(machine.clone()), ask))
            }
        }
    }

    pub(super) fn murmur(&self) -> Result<Secret, String> {
        match self.password.is_empty() {
            true => Err("Enter your murmur password first".into()),
            false => Ok(Secret(self.password.clone())),
        }
    }

    fn new_secret(&self) -> Result<Secret, String> {
        if self.secret.chars().count() < SHORTEST {
            return Err(format!("At least {SHORTEST} characters for the backup"));
        }
        if self.secret != self.repeated {
            return Err("The two passwords differ".into());
        }
        Ok(Secret(self.secret.clone()))
    }

    pub(super) fn secret(
        &mut self,
        ui: &mut Ui,
        (name, label): (&str, &str),
        wrong: Option<&str>,
    ) -> Response {
        let refused = wrong.map(plain);
        let typed = match name {
            "secret" => &mut self.secret,
            "repeated" => &mut self.repeated,
            "others" => &mut self.others,
            _ => &mut self.password,
        };
        Checked::new(("backup", name), label)
            .refused(refused.as_ref())
            .secret()
            .show(ui, typed)
    }

    /// A place on this machine, which can stay empty.
    pub(super) fn place(&mut self, ui: &mut Ui, label: &str, hint: &str) -> Response {
        let wrong = path(&self.file).err().map(|wrong| plain(&wrong));
        Checked::new(("backup", "file"), label)
            .hint(hint)
            .refused(wrong.as_ref())
            .show(ui, &mut self.file)
    }

    fn chooses_secret(&mut self, ui: &mut Ui) {
        kit::note(
            ui,
            "The backup gets a password of its own. Keep it where this machine is not. murmur \
             cannot find it again.",
        );
        let count = self.secret.chars().count();
        let short = format!("At least {SHORTEST} characters");
        let is_short = (count > 0 && count < SHORTEST).then_some(short.as_str());
        let field = self.secret(ui, ("secret", "New password of the backup"), is_short);
        focus_once(&mut self.focused, &field);
        let differ = !self.repeated.is_empty() && self.repeated != self.secret;
        let differ = differ.then_some("The two passwords differ");
        self.secret(ui, ("repeated", "The same again"), differ);
    }

    pub(super) fn makes(&mut self, app: &App, ui: &mut Ui) {
        let own = app.this_machine_name();
        kit::note(
            ui,
            format!(
                "One file with your rooms, messages, logs, settings, templates, texts and Plane \
                 accounts on {own}."
            ),
        );
        self.chooses_secret(ui);
        let folder = app.backup.state.as_ref().map(|state| &state.folder);
        let folder = folder.map_or_else(String::new, |folder| folder.display().to_string());
        self.place(ui, "File or folder, if it is not the usual one", &folder);
        kit::check(ui, &mut self.files, "With sent and received files");
        self.secret(ui, ("password", "Murmur password"), None);
    }

    pub(super) fn automatic(&mut self, app: &App, ui: &mut Ui) {
        kit::check(ui, &mut self.is_on, "Make a backup each day");
        if self.is_on {
            kit::note(
                ui,
                "murmur keeps those of 7 days, then one each week for 4 weeks.",
            );
            self.place(
                ui,
                "Folder, if it is not the usual one",
                "/media/disk/backups",
            );
            kit::check(
                ui,
                &mut self.copies,
                "Keep a copy on your other machines too",
            );
            kit::check(ui, &mut self.files, "With sent and received files");
            let has_secret = app.backup.state.as_ref().is_some_and(|it| it.has_secret);
            if has_secret {
                kit::check(
                    ui,
                    &mut self.renews,
                    "New password for the backups from now on",
                );
            }
            if self.renews {
                self.chooses_secret(ui);
            }
        } else {
            kit::note(ui, "The backups that are there stay.");
        }
        self.secret(ui, ("password", "Murmur password"), None);
    }

    pub(super) fn loses(&mut self, ui: &mut Ui, machine: &Label) {
        let Some(found) = &self.found else {
            if self.failure.is_none() {
                kit::faint(ui, "Looking for what only this machine has");
            }
            return;
        };
        told(ui, found.words(text::FORMS));
        kit::note(
            ui,
            format!(
                "This cannot be undone. {machine} cannot come back by itself, also not with an \
                 old backup."
            ),
        );
        let field = self.secret(ui, ("password", "Murmur password"), None);
        focus_once(&mut self.focused, &field);
    }
}
