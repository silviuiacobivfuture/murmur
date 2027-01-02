//! The folders in which agents can start on a machine, one by one. Each can go. One comes
//! in by its path here, or with the start of an agent there, see `new_agent_allow.rs`.

use eframe::egui::{ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{
    Area, ControlAsk, Failure, Reply, Request, Secret, StartAsk, StartFolders, StartPlace,
    StartReply,
};

use super::{Next, failure_lines};
use crate::{
    app::App,
    kit::{self, Button, Checked},
    starting::Starting,
    text,
    views::fields::setting as row,
};

pub struct Folders {
    machine: Label,
    place: Option<StartPlace>,
    failure: Option<Failure>,
    waiting: bool,
    /// One more folder.
    typed: String,
    /// The machine wants it before it opens more.
    asks: bool,
    password: String,
}

impl Folders {
    pub fn new(machine: Label) -> Self {
        Self {
            machine,
            place: None,
            failure: None,
            waiting: false,
            typed: String::new(),
            asks: false,
            password: String::new(),
        }
    }

    pub fn is_on(&self, machine: &Label) -> bool {
        self.machine == *machine
    }

    pub fn refused(&mut self, failure: Failure) {
        self.waiting = false;
        self.asks |= matches!(
            failure.code.as_str(),
            "proof.password" | "proof.paused" | "proof.wrong_password"
        );
        self.failure = Some(failure);
    }

    pub fn answered(&mut self, reply: Reply) {
        self.waiting = false;
        if matches!(reply, Reply::Control(_)) {
            self.typed.clear();
        }
        // After a change it is read again, as the machine keeps it.
        self.place = match reply {
            Reply::Start(StartReply::Place(place)) => Some(*place),
            _ => None,
        };
    }

    fn look(&mut self, app: &mut App) {
        let machine = self.machine.clone();
        self.failure = None;
        let starting = Starting::Folders(machine.clone());
        self.waiting = app.ask_start(starting, StartAsk::Look { machine });
    }

    /// All of them are sent as a whole, with the yes that is there.
    fn keep(&mut self, app: &mut App, folders: StartFolders, starting: Starting) {
        // It is held no longer than needed.
        let password = std::mem::take(&mut self.password);
        let ask = ControlAsk::Permit {
            machine: self.machine.clone(),
            allowed: true,
            parts: vec![Area::Starts],
            folders: Some(folders),
            password: Some(password).filter(|one| !one.is_empty()).map(Secret),
        };
        self.failure = None;
        self.waiting = app.act(starting.into(), Request::Control(ask));
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let title = format!("Where agents can start on {}", self.machine);
        if super::title(ui, &title) {
            return Next::Close;
        }
        if self.place.is_none() && !self.waiting && self.failure.is_none() {
            self.look(app);
        }
        let waiting = self.waiting.then_some("Asking the machine");
        let blocked = app.model.blocked().or(waiting);
        let mut left = None;
        match &self.place {
            Some(place) if !place.allowed || place.is_paused => {
                let words = format!(
                    "{} does not start agents now. Allow it on the page of the machine first.",
                    self.machine
                );
                kit::note(ui, words);
            }
            Some(place) => left = lines(ui, place, blocked),
            None if self.failure.is_none() => {
                kit::note(ui, "Asking the machine");
            }
            None => {}
        }
        if let Some(failure) = &self.failure {
            failure_lines(ui, failure);
        }
        if self.place.is_none()
            && self.failure.is_some()
            && ui.add(Button::new("Try again").blocked(blocked)).clicked()
        {
            self.look(app);
        }
        if let Some((folders, gone)) = left {
            let starting = Starting::Narrow(self.machine.clone(), gone);
            self.keep(app, folders, starting);
        }
        self.one_more(app, ui, blocked);
        Next::Stay
    }
}

impl Folders {
    /// The field for one more folder, once it is known which there are.
    fn one_more(&mut self, app: &mut App, ui: &mut Ui, blocked: Option<&'static str>) {
        let place = self.place.as_ref();
        let Some(place) = place.filter(|place| place.allowed && !place.is_paused) else {
            return;
        };
        if place.folders.any {
            return;
        }
        let mut folders = place.folders.clone();
        let help = format!(
            "Agents can then start in it and in everything inside, on {}.",
            self.machine
        );
        Checked::new("one more folder", "Allow one more folder")
            .hint("~/projects/shop")
            .help(Some(&help))
            .show(ui, &mut self.typed);
        if self.asks {
            Checked::new("folder password", "Murmur password")
                .secret()
                .help(Some("It goes with your yes, and is not kept."))
                .show(ui, &mut self.password);
        }
        let typed = self.typed.trim().to_owned();
        let blocked = blocked.or(match typed.is_empty() {
            true => Some("Type a folder first"),
            false if !is_path(&typed) => Some("Begin with / or ~, so that the folder is clear"),
            false if folders.list.contains(&typed) => Some("This folder is there already"),
            false if self.asks && self.password.is_empty() => Some("Type your murmur password"),
            false => None,
        });
        let allow = Button::new("Allow this folder").blocked(blocked);
        if ui.add(allow).clicked() {
            folders.list.push(typed.clone());
            let shown = text::one_line(&typed, 200);
            self.keep(app, folders, Starting::Widen(self.machine.clone(), shown));
        }
    }
}

/// Whether it says by itself where it is, on Linux, a Mac or Windows.
pub(crate) fn is_path(typed: &str) -> bool {
    let is_drive = |typed: &str| {
        let mut all = typed.chars();
        all.next().is_some_and(|one| one.is_ascii_alphabetic())
            && all.next() == Some(':')
            && matches!(all.next(), Some('/' | '\\'))
    };
    typed == "~"
        || typed.starts_with(['/', '\\'])
        || typed.starts_with("~/")
        || typed.starts_with("~\\")
        || is_drive(typed)
}

/// Returns what stays if the Human took something away, and what that was.
fn lines(
    ui: &mut Ui,
    place: &StartPlace,
    blocked: Option<&'static str>,
) -> Option<(StartFolders, String)> {
    let StartFolders { list, any } = &place.folders;
    let mut left = None;
    kit::note(
        ui,
        "Agents can always start in folders where your agents worked before.",
    );
    let tallest = (ui.ctx().content_rect().height() - 300.0).max(120.0);
    ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
        if *any {
            let about = "Agents can start everywhere on this machine.";
            let off = Button::new("Turn off").named("Turn off: every folder");
            if row(ui, "Every folder", about, |ui| {
                ui.add(off.blocked(blocked)).clicked()
            }) {
                let folders = StartFolders {
                    list: list.clone(),
                    any: false,
                };
                left = Some((folders, "every folder".to_owned()));
            }
        }
        for folder in list {
            let shown = text::one_line(folder, 200);
            let named = format!("Remove {shown}");
            let remove = Button::new("Remove").named(&named).blocked(blocked);
            if row(ui, &shown, "And everything in it.", |ui| {
                ui.add(remove).clicked()
            }) {
                let others = list.iter().filter(|one| *one != folder);
                let folders = StartFolders {
                    list: others.cloned().collect(),
                    any: *any,
                };
                left = Some((folders, shown));
            }
        }
    });
    if !any && list.is_empty() {
        kit::note(ui, "You allowed no other folder.");
    }
    kit::note(ui, "Agents that run now go on.");
    left
}
