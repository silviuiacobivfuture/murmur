//! One room, with everything about how it works: an overview, its agents, tasks,
//! people, what it is for, the lead, networks, storage, its name, and
//! leaving it.

use std::sync::Arc;

use eframe::egui::{Align, Layout, Ui};
use murmur_core::{EVERYBODY, NameCheck, NameProblem, Named, Recipient};
use murmur_proto::{ArrangeAsk, MachineInfo, Request, Status};

use super::{
    home, humans, limits, nets, room_about, room_agents, room_people, room_state, room_tasks,
    storage, who_leads,
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Edited, Entry, Part, Refused, ValueRow, icon_button},
    manage::Manage,
    overlays::{Overlay, ask_first::AskFirst, pin, rename::Rename},
    people, text,
    theme::{self, Palette},
};

/// Those that are needed often come first and are open. The others say how things
/// are while they are closed.
fn parts(app: &App, status: &Status) -> [Part<'static>; 12] {
    let now = &status.settings;
    let purpose = match text::plain_line(&now.purpose.text, 80) {
        empty if empty.is_empty() => "Nothing written yet".into(),
        purpose => purpose,
    };
    let part = |id, glyph, title, folded| Part {
        id,
        glyph,
        title,
        folded,
    };
    let name = status.room.as_ref().map_or("", |room| room.as_str());
    [
        part("state", icons::CROWN, "Overview", None),
        part("agents", icons::ROBOT, "Agents", None),
        part("tasks", icons::CHECKS, "Tasks and projects", None),
        part(
            "people",
            icons::USERS_THREE,
            "People",
            Some(humans::in_short(app, status)),
        ),
        part(
            "machines",
            icons::LAPTOP,
            "Machines and phones",
            Some(room_people::in_short(status)),
        ),
        part("about", icons::FILE, "What it is for", Some(purpose)),
        part(
            "leads",
            icons::CROWN,
            "The lead",
            Some(who_leads::in_short(status)),
        ),
        part(
            "nets",
            icons::PLUGS,
            "Networks",
            Some(room_state::net_words(status)),
        ),
        part(
            "limits",
            icons::HAND_PALM,
            "Limits",
            Some(limits::in_short(status)),
        ),
        part(
            "used",
            icons::COINS,
            "Usage",
            Some("Tokens, the context and what it cost".into()),
        ),
        part(
            "storage",
            icons::FILES,
            "Storage",
            Some(storage::in_short(app)),
        ),
        part(
            "name",
            icons::STACK,
            "Name and leaving",
            Some(format!("Its name is {name}")),
        ),
    ]
}

/// Under which name the page keeps its place. Each room has its own, which stays
/// if the room is renamed.
pub fn name_of(status: &Status) -> String {
    // The status names no room if there is only one.
    let id = people::shown(status).map_or("", |room| &room.id);
    format!("room {id}")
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
                kit::text(ui, room.as_str(), theme::bold(theme::PAGE), None);
                if let Some(mark) = people::shown(status).and_then(people::mark) {
                    let guest = Palette::of(ui).guest;
                    kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
                }
            });
        });
    });
    let parts = parts(app, status);
    kit::sections(ui, &name_of(status), &parts, |ui, part| match part {
        "state" => room_state::show(app, ui, status),
        "agents" => room_agents::show(app, ui, status),
        "tasks" => room_tasks::show(app, ui, status),
        "people" => humans::show(app, ui, status),
        "machines" => room_people::show(app, ui, status),
        "about" => room_about::show(app, ui, status),
        "leads" => who_leads::show(app, ui, status),
        "nets" => kit::block(ui, |ui| nets::show(app, ui, status)),
        "limits" => limits::show(app, ui, status),
        "used" => limits::used::show(app, ui),
        "storage" => kit::block(ui, |ui| storage::show(app, ui)),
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
    let mut button = Button::new("Message all").icon(icons::CHAT_TEXT);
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
        about: "Its texts, roles and settings, for another room.",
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
    let edited = kit::block(ui, |ui| row.show(ui, check));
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

fn leave(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(room) = status.room.as_ref() else {
        return;
    };
    kit::block(ui, |ui| {
        let words = format!(
            "Takes {} out of {room}. You see what is lost before anything happens. To take out \
             another machine, remove it under Machines.",
            app.this_machine_name()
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
