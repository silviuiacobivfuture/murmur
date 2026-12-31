//! One room, with everything about how it works: whether it is ready, its agents,
//! what it is for, approvals, tasks, people, password and PIN, networks, storage,
//! its name, and leaving it.

use std::sync::Arc;

use eframe::egui::{Align, Layout, Ui};
use murmur_core::{EVERYBODY, NameCheck, NameProblem, Named, Recipient};
use murmur_proto::{ArrangeAsk, MachineInfo, Request, Status};

use super::{
    fields::setting, home, nets, room_about, room_agents, room_people, room_ready, room_tasks,
    storage,
};
use crate::{
    action::PinChange,
    app::{App, View},
    icons,
    kit::{self, Button, Edited, Entry, Part, Refused, ValueRow, icon_button},
    manage::Manage,
    overlays::{Overlay, ask_first::AskFirst, pin, pin::PinPrompt, rename::Rename, room::What},
    people, text,
    theme::{self, Palette, Tone},
};

const PARTS: [(&str, &str, &str); 10] = [
    ("ready", icons::CROWN, "Ready to work"),
    ("agents", icons::ROBOT, "Agents"),
    ("about", icons::FILE, "What it is for"),
    ("approvals", icons::HAND_PALM, "Approvals"),
    ("tasks", icons::CHECKS, "Tasks and projects"),
    ("people", icons::USERS_THREE, "People and machines"),
    ("safety", icons::LOCK, "Password and PIN"),
    ("nets", icons::PLUGS, "Networks"),
    ("storage", icons::FILES, "Storage"),
    ("name", icons::STACK, "Name and leaving"),
];

/// Under which name the page keeps its place. Each room has its own.
pub fn name_of(status: &Status) -> String {
    let room = status.room.as_ref();
    format!("room {}", room.map_or("", |room| room.as_str()))
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Arc<Status>) {
    let Some(room) = status.room.as_ref() else {
        return;
    };
    let small = theme::is_small(ui);
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "All rooms").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            menu(app, ui, room.as_str());
            message_all(app, ui, small);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, room.as_str(), theme::bold(theme::TITLE), None);
                if let Some(mark) = people::shown(status).and_then(people::mark) {
                    let guest = Palette::of(ui).guest;
                    kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
                }
            });
        });
    });
    let parts = PARTS.map(|(id, glyph, title)| Part { id, glyph, title });
    kit::sections(ui, &name_of(status), &parts, |ui, part| match part {
        "ready" => room_ready::show(app, ui, status),
        "agents" => room_agents::show(app, ui, status),
        "about" => room_about::show(app, ui, status),
        "approvals" => room_tasks::approvals(app, ui, &status.settings),
        "tasks" => room_tasks::show(app, ui, status),
        "people" => room_people::show(app, ui, status),
        "safety" => safety(app, ui, status),
        "nets" => kit::card(ui, |ui| nets::show(app, ui, status)),
        "storage" => kit::card(ui, |ui| storage::show(app, ui)),
        _ => {
            name(app, ui, status);
            leave(app, ui, status);
        }
    });
}

fn message_all(app: &mut App, ui: &mut Ui, small: bool) {
    let Ok(all) = EVERYBODY.parse::<murmur_core::Label>() else {
        return;
    };
    let nobody = (app.model.count_in(&all) == 0).then_some("No agent is in the room yet");
    let mut button = Button::new("Message all").icon(icons::CHAT_TEXT).primary();
    if small {
        button = button.icon_only().tip("Message all");
    }
    if ui.add(button.blocked(nobody)).clicked() {
        app.open(Recipient::Group(all));
    }
}

fn menu(app: &mut App, ui: &mut Ui, room: &str) {
    let entries = [Entry {
        glyph: icons::FILE,
        name: "Save as a template",
        about: "Its texts and roles, for another room.",
        blocked: app.model.blocked(),
    }];
    let label = format!("More for {room}");
    if kit::action_menu(ui, "room menu", &label, &entries).is_some() {
        app.overlay = Some(Overlay::Rename(Rename::template()));
    }
}

/// Why the room itself cannot be changed from here.
pub fn fixed(app: &App) -> Option<String> {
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
    kit::card(ui, |ui| defaults(app, ui));
}

/// What the next room begins with. It is set in the settings, for all rooms.
fn defaults(app: &mut App, ui: &mut Ui) {
    let word = |is_set: bool| if is_set { "set" } else { "not set" };
    let about = match app.loaded.defaults() {
        Some(Ok(now)) => {
            let (password, pin) = (word(now.password), word(now.pin));
            format!("Password: {password} · PIN: {pin}")
        }
        Some(Err(_)) => "Not known".into(),
        None => "Asking".into(),
    };
    let open = setting(ui, "Defaults for new rooms", &about, |ui| {
        let open = Button::new("Settings").named("Open the settings");
        ui.add(open.icon(icons::GEAR)).clicked()
    });
    if open {
        app.go(View::Settings);
    }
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
            "You need one before anything may pass without asking you, such as with Auto. If \
             your agents run commands without asking you, set one too. Without it, they \
             could allow their own messages or write as you.",
        );
    }
    kit::note(
        ui,
        "With a PIN, murmur asks for it once before you write messages, allow messages or \
         change settings. The window locks again after 10 minutes without input, or with \
         Ctrl+L. Notifications can then no longer allow a message.",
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
