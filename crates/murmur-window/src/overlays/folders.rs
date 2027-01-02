//! The folders in which agents can start on a machine, one by one. Each can go. One comes
//! in with the start of an agent there, see `new_agent_allow.rs`.

use eframe::egui::{ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{
    Area, ControlAsk, Failure, Reply, Request, StartAsk, StartFolders, StartPlace, StartReply,
};

use super::{Next, failure_lines};
use crate::{
    app::App,
    kit::{self, Button},
    starting::Starting,
    text,
    views::fields::setting as row,
};

pub struct Folders {
    machine: Label,
    place: Option<StartPlace>,
    failure: Option<Failure>,
    waiting: bool,
}

impl Folders {
    pub fn new(machine: Label) -> Self {
        Self {
            machine,
            place: None,
            failure: None,
            waiting: false,
        }
    }

    pub fn is_on(&self, machine: &Label) -> bool {
        self.machine == *machine
    }

    pub fn refused(&mut self, failure: Failure) {
        self.waiting = false;
        self.failure = Some(failure);
    }

    pub fn answered(&mut self, reply: Reply) {
        self.waiting = false;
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

    /// What is left is sent as a whole, with the yes that is there. It never opens more.
    fn keep(&mut self, app: &mut App, folders: StartFolders, gone: String) {
        let ask = ControlAsk::Permit {
            machine: self.machine.clone(),
            allowed: true,
            parts: vec![Area::Starts],
            folders: Some(folders),
            password: None,
        };
        self.failure = None;
        let starting = Starting::Narrow(self.machine.clone(), gone);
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
            self.keep(app, folders, gone);
        }
        Next::Stay
    }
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
    kit::note(
        ui,
        "To allow one more, start an agent in it. Agents that run now go on.",
    );
    left
}
