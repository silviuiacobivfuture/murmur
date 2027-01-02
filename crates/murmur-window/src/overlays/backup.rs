//! What is asked about backups: a new one, the automatic ones, one to bring back, and a
//! machine that is lost. What is typed is held only while this is open.

mod bring;
mod fields;

use std::{collections::BTreeSet, path::PathBuf};

use eframe::egui::{Id, Key, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{
    BackupAsk, BackupMade, BackupReply, Failure, LostPreview, Request, RestorePreview, Restored,
};

use super::Next;
use crate::{
    action::Action,
    app::App,
    backup::Backing,
    icons,
    kit::{self, Button},
    text,
    theme::{self, Tone},
};

#[derive(Clone, PartialEq, Eq)]
pub enum What {
    Make,
    Auto,
    Restore,
    Lost(Label),
}

pub struct BackupSheet {
    what: What,
    /// A file, or the folder of the automatic ones.
    file: String,
    /// The password of the backup.
    secret: String,
    repeated: String,
    /// That of murmur, on this machine.
    password: String,
    /// That of murmur, on the machine through which this one logs in.
    others: String,
    /// Of one of the Human's machines, if murmur found none or another one.
    address: String,
    is_on: bool,
    copies: bool,
    files: bool,
    /// The automatic ones get a new password.
    renews: bool,
    machine: String,
    /// The machines that answer now are lost all the same.
    are_lost: Option<bool>,
    named: BTreeSet<Label>,
    preview: Option<RestorePreview>,
    made: Option<BackupMade>,
    restored: Option<Restored>,
    /// It came back without another machine.
    is_alone: bool,
    found: Option<LostPreview>,
    missed: Option<Vec<Label>>,
    asked: Option<Backing>,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

/// The fields whose earlier texts must be forgotten.
pub fn secrets() -> [Id; 4] {
    ["secret", "repeated", "password", "others"]
        .map(|name| Id::unique(("field", Id::unique(("checked", ("backup", name))))))
}

/// What would be sent.
type Ready = (Backing, BackupAsk);

/// The path that was typed. The home folder can be short.
fn path(typed: &str) -> Result<PathBuf, String> {
    let typed = typed.trim();
    let path = match typed.strip_prefix("~/") {
        Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        None => typed.into(),
    };
    match path.is_absolute() {
        true => Ok(path),
        false => Err("Type the whole path, from /, ~ or C:\\ on".into()),
    }
}

impl BackupSheet {
    pub fn new(what: What, app: &App) -> Self {
        let state = app.backup.state.as_ref();
        let auto = state.map(|state| state.auto.clone()).unwrap_or_default();
        let is_auto = what == What::Auto;
        let folder = auto.folder.filter(|_| is_auto);
        Self {
            file: folder.map_or_else(String::new, |folder| folder.display().to_string()),
            secret: String::new(),
            repeated: String::new(),
            password: String::new(),
            others: String::new(),
            address: String::new(),
            // Who opens it while they are off wants them.
            is_on: true,
            copies: auto.copies,
            files: auto.files && is_auto,
            renews: !state.is_some_and(|state| state.has_secret),
            machine: app.this_machine_name(),
            are_lost: None,
            named: BTreeSet::new(),
            preview: None,
            made: None,
            restored: None,
            is_alone: false,
            found: None,
            missed: None,
            asked: None,
            failure: None,
            waiting: false,
            focused: false,
            what,
        }
    }

    /// To bring back this one.
    pub fn of(file: &std::path::Path, app: &App) -> Self {
        Self {
            file: file.display().to_string(),
            ..Self::new(What::Restore, app)
        }
    }

    /// An answer for an earlier sheet is not for this one.
    pub fn asked_for(&self, what: &Backing) -> bool {
        self.waiting && self.asked.as_ref() == Some(what)
    }

    pub fn refused(&mut self, failure: Failure) {
        self.password.clear();
        self.others.clear();
        self.failure = Some(failure);
        (self.waiting, self.focused) = (false, false);
    }

    pub fn answered(&mut self, reply: BackupReply) {
        (self.waiting, self.focused) = (false, false);
        match reply {
            BackupReply::Made(made) => self.made = Some(made),
            BackupReply::Preview(preview) => self.preview = Some(preview),
            BackupReply::Restored(restored) => {
                self.secret.clear();
                self.restored = Some(restored);
            }
            BackupReply::Lost(found) => self.found = Some(found),
            BackupReply::Removed { missed } => self.missed = Some(missed),
            BackupReply::State(_) => {}
        }
    }

    fn title(&self) -> (String, &'static str) {
        match &self.what {
            What::Make if self.made.is_some() => ("The backup is ready".into(), ""),
            What::Make => ("Make a backup".into(), "Make the backup"),
            What::Auto => ("Automatic backups".into(), "Save"),
            What::Restore if self.restored.is_some() => ("The backup is back".into(), ""),
            What::Restore if self.preview.is_some() => ("Restore".into(), "Bring it back"),
            What::Restore => ("Restore".into(), "Show what is in it"),
            What::Lost(machine) if self.missed.is_some() => (format!("{machine} is removed"), ""),
            What::Lost(machine) => (format!("Is {machine} lost?"), "It is lost"),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, label) = self.title();
        if super::title(ui, &title) {
            return Next::Close;
        }
        if let (What::Lost(machine), Some(missed)) = (&self.what, &self.missed) {
            return super::own::gone(app, ui, machine, missed);
        }
        if let What::Lost(machine) = &self.what
            && self.asked.is_none()
        {
            let ask = BackupAsk::LookLost {
                machine: machine.clone(),
            };
            self.send(app, (Backing::LookLost(machine.clone()), ask));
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
                self.contents(app, ui);
                if let Some(failure) = &self.failure {
                    super::failure_lines(ui, failure);
                }
                if self.waiting {
                    kit::faint(ui, "This can take some minutes");
                }
            });
        if label.is_empty() {
            return match ui.add(Button::new("Done").primary()).clicked() {
                true => Next::Close,
                false => Next::Stay,
            };
        }
        let checked = match self.waiting {
            true => Err("Working on it".to_owned()),
            false => self.check(),
        };
        let missing = checked.as_ref().err().map(String::as_str);
        let blocked = app.model.blocked().or(missing);
        let mut pressed = false;
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let button = Button::new(label).blocked(blocked);
                let button = match self.what {
                    What::Lost(_) => button.danger(),
                    _ => button.primary(),
                };
                pressed = ui.add(button).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
            });
        });
        let is_free = next == Next::Stay && blocked.is_none();
        if (pressed || enter)
            && is_free
            && let Ok(ready) = checked
        {
            self.send(app, ready);
        }
        next
    }

    fn send(&mut self, app: &mut App, (backing, ask): Ready) {
        self.failure = None;
        self.password.clear();
        self.others.clear();
        // To bring one back needs the password that showed it.
        if self.what != What::Restore {
            self.secret.clear();
        }
        self.repeated.clear();
        self.asked = Some(backing.clone());
        self.waiting = app.act(Action::Backup(backing), Request::Backup(ask));
    }

    fn contents(&mut self, app: &App, ui: &mut Ui) {
        match self.what.clone() {
            What::Make => match &self.made {
                Some(made) => is_made(ui, made),
                None => self.makes(app, ui),
            },
            What::Auto => self.automatic(app, ui),
            What::Restore => match (&self.restored, &self.preview) {
                (Some(restored), _) => is_back(ui, restored, self.is_alone),
                (None, Some(_)) => self.brings(ui),
                (None, None) => self.reads(app, ui),
            },
            What::Lost(machine) => self.loses(ui, &machine),
        }
    }
}

fn is_made(ui: &mut Ui, made: &BackupMade) {
    kit::badge(ui, icons::CHECK_CIRCLE, &text::size(made.bytes), Tone::Good);
    kit::note(ui, made.file.display().to_string());
    kit::note(ui, made.has.words());
    kit::note(
        ui,
        "Keep it on another computer or disk too. Without its password nobody can open it, and \
         murmur cannot find the password.",
    );
}

fn is_back(ui: &mut Ui, restored: &Restored, is_alone: bool) {
    if !restored.rooms.is_empty() {
        let rooms = murmur_proto::names_of(&restored.rooms);
        kit::badge(ui, icons::CHECK_CIRCLE, &rooms, Tone::Good);
    }
    kit::note(ui, "murmur opens its data again now.");
    for line in restored.words(is_alone) {
        kit::note(ui, line);
    }
}
