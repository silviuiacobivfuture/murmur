//! The folders of a machine, to choose one or to make one. Only what is in the home
//! folder is listed.

use eframe::egui::{Id, ScrollArea, Ui};
use murmur_proto::{StartAsk, StartList};

use super::{
    Next,
    new_agent::NewAgent,
    new_agent_allow::Allow,
    new_agent_form::homely,
    parts::{plain_row, two_lines},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked, Refused, Row, icon_button},
    starting::Starting,
    text::one_line,
    theme::{self, Tone},
};

pub struct Folders {
    list: StartList,
    /// The folder that is read now.
    is_reading: bool,
    /// Agents may start in the one that is shown.
    is_allowed: bool,
    /// The name of a new folder in it.
    made: String,
}

impl NewAgent {
    pub(super) fn browse(&mut self, app: &mut App, folder: Option<String>, is_allowed: bool) {
        let before = self.list.take();
        self.list = Some(Folders {
            list: before.map(|before| before.list).unwrap_or_default(),
            is_reading: true,
            is_allowed,
            made: String::new(),
        });
        let machine = self.machine.clone();
        let starting = Starting::Browse(machine.clone(), folder.clone());
        self.send(app, starting, StartAsk::Browse { machine, folder });
        if self.waiting.is_none() {
            self.stop_reading();
        }
    }

    pub(super) fn listed(&mut self, list: StartList) {
        if let Some(folders) = &mut self.list {
            folders.list = list;
        }
        self.stop_reading();
    }

    pub(super) fn stop_reading(&mut self) {
        if let Some(folders) = &mut self.list {
            folders.is_reading = false;
        }
    }

    /// As far as it can be known here. The machine checks it in any case.
    fn may_use(&self, path: &str) -> bool {
        let (Some(place), Some(folders)) = (&self.place, &self.list) else {
            return false;
        };
        let is_in = |folder: &str| {
            path.strip_prefix(folder)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '\\']))
        };
        let mut known = folders.list.folders.iter().chain(&place.recent);
        place.folders.any
            || folders.is_allowed
            || place.folders.list.iter().any(|one| is_in(one))
            || known.any(|one| one.allowed && is_in(&one.path))
    }

    pub(super) fn folders(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (Some(place), Some(folders)) = (&self.place, &mut self.list) else {
            self.list = None;
            return Next::Stay;
        };
        let mut is_left = false;
        kit::controls(ui, |ui| {
            is_left = icon_button(ui, icons::ARROW_LEFT, "Back").clicked();
            let title = format!("Folders on {}", self.machine);
            kit::text(ui, title, theme::bold(theme::PAGE), None);
        });
        let list = &folders.list;
        let is_reading = folders.is_reading;
        let mut goes = None;
        kit::controls(ui, |ui| {
            if let Some(parent) = &list.parent
                && icon_button(ui, icons::ARROW_UP, "One folder up").clicked()
            {
                goes = Some((parent.clone(), false));
            }
            let path = match list.path.is_empty() || list.path == place.home {
                true => "Home folder".into(),
                false => homely(place, &list.path),
            };
            kit::text(ui, path, theme::medium(theme::BODY), None);
        });
        let below = 2.0 * theme::control(ui) + 90.0;
        let below = below + if self.failure.is_some() { 110.0 } else { 0.0 };
        ScrollArea::vertical()
            .id_salt(("folders", &list.path))
            .max_height((ui.available_height() - below).max(120.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if is_reading {
                    kit::faint(ui, "Reading the folder");
                } else if list.folders.is_empty() && self.failure.is_none() {
                    kit::note(ui, "There is no folder in it.");
                }
                for folder in list.folders.iter().filter(|_| !is_reading) {
                    let name = one_line(&folder.name, 80);
                    let row = Row {
                        id: Id::unique(("browse", &folder.path)),
                        height: theme::pressable(ui, 40.0),
                        selected: false,
                        bleed: kit::PADDING,
                        name: &name,
                    };
                    let pressed = plain_row(ui, &row, |ui| {
                        kit::icon(ui, icons::FOLDER, theme::ICON_LIST, Tone::Plain);
                        kit::right(ui, |ui| {
                            kit::leads(ui);
                            two_lines(ui, 20.0, |ui| {
                                kit::text(ui, &name, theme::medium(theme::BODY), None);
                            });
                        });
                    });
                    if pressed {
                        goes = Some((folder.path.clone(), folder.allowed));
                    }
                }
                if list.more {
                    kit::note(ui, "There are more than murmur shows.");
                }
            });
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let typed = folders.made.trim().to_owned();
        let wrong = if typed.contains(['/', '\\']) || typed.starts_with('.') {
            Some("This cannot be the name of a folder")
        } else if list.folders.iter().any(|one| one.name == typed) {
            Some("This folder is there already")
        } else {
            None
        };
        let refused = wrong.map(|what| Refused {
            what: what.into(),
            why: String::new(),
            instead: None,
        });
        Checked::new("start made", "Make a new folder in it")
            .hint("Name")
            .refused(refused.as_ref())
            .show(ui, &mut folders.made);
        let within = list.path.clone();
        let why_not = match (is_reading, within.is_empty()) {
            (true, _) => Some("Reading the folder"),
            (_, true) => Some("It is not known"),
            _ => wrong,
        };
        let word = match typed.is_empty() {
            true => "Use this folder",
            false => "Make and use it",
        };
        let mut is_used = false;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let blocked = app.model.blocked().or(why_not);
                let go = Button::new(word).primary().blocked(blocked);
                is_used = ui.add(go).clicked();
                is_left |= ui.add(Button::new("Cancel")).clicked();
            });
        });
        if is_left {
            self.list = None;
            self.failure = None;
        } else if is_used {
            self.take_folder(app, within, &typed);
        } else if let Some((path, is_allowed)) = goes {
            self.browse(app, Some(path), is_allowed);
        }
        Next::Stay
    }

    fn take_folder(&mut self, app: &App, within: String, new: &str) {
        let slash = if within.contains('\\') { '\\' } else { '/' };
        let path = match new.is_empty() {
            true => within.clone(),
            false => format!("{within}{slash}{new}"),
        };
        let may_use = self.may_use(&path);
        self.choose(app, Some(path), !new.is_empty());
        if !may_use {
            // One that is not there yet cannot be allowed, but the one around it can.
            self.allow = Allow::of(Some(within));
        }
    }
}
