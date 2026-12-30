//! One room: its name, who is in it, password and PIN, networks, lead, storage,
//! and leaving it.

use std::sync::Arc;

use eframe::egui::{Align, Layout, Ui};
use murmur_core::{NameCheck, NameProblem, Named};
use murmur_proto::{ArrangeAsk, MachineInfo, Request, Status};

use super::{home, humans, nets, overview, roles, storage};
use crate::{
    action::PinChange,
    app::{App, View},
    icons,
    kit::{self, Button, Edited, Part, Refused, ValueRow, icon_button, machine_icon},
    manage::Manage,
    overlays::{Overlay, ask_first::AskFirst, pin, pin::PinPrompt, room::What},
    people, text,
    theme::{self, Palette, Tone},
};

const PARTS: [(&str, &str, &str); 7] = [
    ("name", icons::STACK, "Name"),
    ("people", icons::USERS_THREE, "Who is in it"),
    ("safety", icons::LOCK, "Password and PIN"),
    ("nets", icons::PLUGS, "Networks"),
    ("lead", icons::CROWN, "Lead"),
    ("storage", icons::FILES, "Storage"),
    ("leave", icons::SIGN_IN, "Leave"),
];

pub fn show(app: &mut App, ui: &mut Ui, status: &Arc<Status>) {
    let Some(room) = status.room.as_ref() else {
        return;
    };
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "All rooms").clicked() {
            app.go_back();
        }
        kit::text(ui, room.as_str(), theme::bold(theme::TITLE), None);
        if let Some(mark) = people::shown(status).and_then(people::mark) {
            let guest = Palette::of(ui).guest;
            kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
        }
    });
    let parts = PARTS.map(|(id, glyph, title)| Part { id, glyph, title });
    // Each room keeps its place on the page.
    kit::sections(ui, &format!("room {room}"), &parts, |ui, part| match part {
        "name" => name(app, ui, status),
        "people" => people_of(app, ui, status),
        "safety" => safety(app, ui, status),
        "nets" => kit::card(ui, |ui| nets::show(app, ui, status)),
        "lead" => roles::settings(app, ui, status),
        "storage" => kit::card(ui, |ui| storage::show(app, ui)),
        _ => leave(app, ui, status),
    });
}

/// Why the room itself cannot be changed from here.
fn fixed(app: &App) -> Option<String> {
    let blocked = app.model.blocked().map(Into::into);
    app.model.guest().or(blocked)
}

fn name(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(room) = status.room.clone() else {
        return;
    };
    let others = app.rooms().iter().filter(|one| !one.is_shown);
    let others: Vec<_> = others.map(|one| one.name.clone()).collect();
    let check = |typed: &str| {
        let check = NameCheck::new(Named::Room).taken(&others).now(&room);
        let error = check.check(typed).err()?;
        (error.problem != NameProblem::Same).then(|| Refused::from(&error))
    };
    let fixed = fixed(app);
    let row = ValueRow {
        blocked: fixed.as_deref(),
        help: Some("Everything in the room stays. Others join with the new name from then on."),
        ..ValueRow::new("room name", "Name", room.as_str())
    };
    let edited = kit::card(ui, |ui| row.show(ui, check));
    if let Some(Edited::Saved(new)) = edited
        && let Ok(name) = new.parse::<murmur_core::Label>()
    {
        let action = Manage::Rename {
            from: room.to_string(),
            to: new,
            late: None,
        };
        let request = Request::Arrange(ArrangeAsk::RenameRoom { name });
        app.act(action.into(), request);
    }
    let is_old = |machine: &MachineInfo| {
        let facts = machine.facts.as_ref();
        facts.is_some_and(|facts| facts.version.starts_with("0.3."))
    };
    if status.machines.iter().any(is_old) {
        let words = "Machines with murmur 0.3 show the old name until they are updated.";
        kit::note(ui, words);
    }
}

fn people_of(app: &mut App, ui: &mut Ui, status: &Status) {
    kit::card(ui, |ui| humans::show(app, ui, status));
    kit::card(ui, |ui| {
        for machine in &status.machines {
            machine_line(ui, machine);
        }
        kit::line(ui, 28.0, |ui| {
            kit::icon(ui, icons::DEVICE_MOBILE, theme::ICON_LIST, Tone::Plain);
            kit::text(ui, "Phones", theme::medium(theme::BODY), None);
            let phones: Vec<_> = status.phones.iter().map(|phone| phone.as_str()).collect();
            kit::faint(
                ui,
                match phones.is_empty() {
                    true => "None".into(),
                    false => phones.join(", "),
                },
            );
        });
        let blocked = app.model.blocked();
        let add = Button::new("Add agents").icon(icons::ROBOT);
        if ui.add(add.blocked(blocked)).clicked() {
            app.choose_members();
        }
        if let Some(lacks) = people::lacks(status) {
            kit::note(ui, format!("Not ready: the room needs {lacks}."));
        }
        let more = Button::new("Machines and phones").icon(icons::GEAR);
        if ui.add(more).clicked() {
            app.go(View::Settings);
        }
        if status.machines.len() == 1 {
            kit::note(ui, overview::ALONE);
        }
    });
}

fn machine_line(ui: &mut Ui, machine: &MachineInfo) {
    kit::line(ui, 28.0, |ui| {
        let glyph = machine_icon(machine.is_this);
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
        kit::right(ui, |ui| {
            match machine.online {
                true => kit::badge(ui, icons::CHECK_CIRCLE, "Online", Tone::Good),
                false => kit::badge(ui, icons::WIFI_SLASH, "Offline", Tone::Plain),
            };
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = machine.name.as_str();
                kit::text(ui, name, theme::medium(theme::BODY), None);
                people::badge(ui, machine);
                let agents = text::plural(machine.agents.len() as u64, "agent", "agents");
                kit::faint(ui, agents);
            });
        });
    });
}

fn safety(app: &mut App, ui: &mut Ui, status: &Status) {
    let fixed = fixed(app);
    kit::card(ui, |ui| {
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let change = Button::new("Change").named("Change the password");
                if ui.add(change.blocked(fixed.as_deref())).clicked() {
                    app.edit_room(What::Password);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, "Password", theme::medium(theme::BODY), None);
                    kit::faint(ui, "Lets a machine join as yours");
                });
            });
        });
    });
    kit::card(ui, |ui| control_pin(app, ui, status.pin_set));
}

fn control_pin(app: &mut App, ui: &mut Ui, set: bool) {
    let blocked = app.model.blocked();
    let mut change = None;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if set {
                let remove = Button::new("Remove").icon(icons::TRASH).blocked(blocked);
                if ui.add(remove).clicked() {
                    change = Some(PinChange::Remove);
                }
                if ui.add(Button::new("Change").blocked(blocked)).clicked() {
                    change = Some(PinChange::Change);
                }
            } else if ui
                .add(Button::new("Set a PIN").icon(icons::LOCK).blocked(blocked))
                .clicked()
            {
                change = Some(PinChange::Set);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "PIN", theme::medium(theme::BODY), None);
                let (glyph, word, tone) = match (set, app.model.is_locked()) {
                    (false, _) => (icons::LOCK_OPEN, "Not set", Tone::Plain),
                    (true, true) => (icons::LOCK, "Set, locked", Tone::Good),
                    (true, false) => (icons::LOCK_OPEN, "Set, unlocked", Tone::Accent),
                };
                kit::badge(ui, glyph, word, tone);
            });
        });
    });
    if !set {
        kit::note(
            ui,
            "Needed before anything may pass without asking you, such as with Auto. Also set one \
             if your agents run commands without asking you: they could then use murmur to allow \
             their own messages or write as you.",
        );
    }
    kit::note(
        ui,
        "With a PIN, sending as you, allowing messages and changing settings ask for it once. \
         The window locks again after 10 minutes without input, or with Ctrl+L. Notifications \
         can then no longer allow a message.",
    );
    if let Some(change) = change {
        app.overlay = Some(Overlay::Pin(PinPrompt::edit(change)));
    }
}

fn leave(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(room) = status.room.as_ref() else {
        return;
    };
    kit::card(ui, |ui| {
        let words = format!(
            "Takes this machine out of {room}. You see what is lost before anything happens."
        );
        kit::note(ui, words);
        let leave = Button::new("Leave this room").danger();
        if ui.add(leave.blocked(app.model.blocked())).clicked() {
            let ask = leaving(app, status, room.to_string());
            pin::before(app, Overlay::AskFirst(Box::new(ask)));
        }
    });
    ui.add_space(home::AFTER);
}

fn leaving(app: &App, status: &Status, room: String) -> AskFirst {
    let is_last = status.machines.len() == 1;
    let own = app.this_machine_name();
    let agents = status.machines.iter().filter(|machine| machine.is_this);
    let count: usize = agents.map(|machine| machine.agents.len()).sum();
    let title = match is_last {
        true => "No other machine is in it, so all of it is lost:".into(),
        false => format!("What is deleted on {own}:"),
    };
    let mut lines = vec!["Messages, clips and files of this room".to_owned()];
    if count > 0 {
        let leaves = text::plural(count as u64, "agent leaves", "agents leave");
        let keeps = match count {
            1 => "Its Claude keeps",
            _ => "Their Claudes keep",
        };
        lines.push(format!("{leaves} it. {keeps} running"));
    }
    if !is_last {
        lines.push("To come back, it has to join again".into());
    }
    let action = Manage::Leave(room.clone()).into();
    AskFirst {
        effects: Some((title, lines)),
        typed: is_last.then(|| (room.clone(), "the room")),
        rest: (!is_last).then_some("the other machines keep the room and what they have."),
        on: Some(own),
        ..AskFirst::new(
            format!("Leave {room}?"),
            "Leave the room",
            action,
            Request::Leave,
        )
    }
}
