//! Machines with different versions, and new versions of murmur.

use eframe::egui::Ui;
use murmur_proto::{
    MachineVersion, Reply, Request, Update, UpdateAnswer, UpdateAsk, UpdateNotice, Versions,
    Waiting,
};

use super::{home, waiting_line};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Button, Chosen, Updating, Versioned},
    text::{self, clean, one_line, plural},
    theme::{self, Palette, Tone},
};

/// Whether the Human still has to say what to do about them.
fn is_open(versions: &Versions) -> bool {
    !versions.later && !versions.running
}

/// Different versions go before all else, because they hold up the rest.
pub fn is_first(what: &Waiting) -> bool {
    matches!(what, Waiting::Versions { versions } if is_open(versions))
}

/// What is told on Home, but waits for nobody.
pub fn is_quiet(what: &Waiting) -> bool {
    match what {
        Waiting::Versions { versions } => !is_open(versions),
        what => matches!(what, Waiting::Update { .. }),
    }
}

pub fn title(versions: &Versions) -> String {
    let behind = versions
        .machines
        .iter()
        .filter(|machine| !machine.is_newest);
    let behind: Vec<_> = behind.map(|machine| machine.machine.as_str()).collect();
    let who = match behind.as_slice() {
        [one] => format!("{one} needs"),
        [one, other] => format!("{one} and {other} need"),
        all => format!("{} machines need", all.len()),
    };
    format!("Different versions: {who} {}", versions.target)
}

fn version(machine: &MachineVersion) -> String {
    match machine.version.as_deref() {
        None => "0.1.1 or older".into(),
        Some("?") => "version not known yet".into(),
        Some(version) => one_line(version, 40),
    }
}

/// What a line of the list says, which the kit only borrows.
struct Said {
    version: String,
    away: Option<String>,
    waits: Option<String>,
    running: Option<String>,
}

pub fn versions(app: &mut App, ui: &mut Ui, room: &str, versions: &Versions) {
    let target = &versions.target;
    let now = text::now();
    let said: Vec<_> = versions
        .machines
        .iter()
        .map(|one| Said {
            version: match one.is_newest {
                true => target.clone(),
                false => version(one),
            },
            away: (!one.online).then(|| match one.since {
                0 => "some time".into(),
                since => text::span(since, now),
            }),
            waits: (one.waiting > 0)
                .then(|| plural(one.waiting.into(), "thing waits", "things wait")),
            running: matches!(one.update, Some(Update::Running)).then(|| {
                format!(
                    "{} loads and checks {target}. Its agents keep running",
                    one.machine
                )
            }),
        })
        .collect();
    let own = app.model.status.iter().flat_map(|status| &status.machines);
    let own = own.into_iter().find(|machine| machine.is_this);
    let own = own.map(|machine| machine.name.clone());
    let asked = &app.board.asked_owners;
    let is_asked = |one: &MachineVersion| asked.contains(&(one.machine.clone(), target.clone()));
    let list: Vec<_> = versions
        .machines
        .iter()
        .zip(&said)
        .map(|(one, said)| Versioned {
            name: one.machine.as_str(),
            is_this: own.as_ref() == Some(&one.machine),
            human: one.human.as_ref().map(|human| human.as_str()),
            version: &said.version,
            away: said.away.as_deref(),
            waits: said.waits.as_deref(),
            update: match (&one.update, &said.running) {
                _ if one.is_newest => None,
                (_, Some(words)) => Some(Updating::Running {
                    share: None,
                    said: words,
                }),
                (Some(Update::Failed(failure)), _) => Some(Updating::Failed(failure)),
                _ if one.human.is_some() => is_asked(one).then_some(Updating::Asked),
                _ => (versions.running && !one.online).then_some(Updating::Later),
            },
        })
        .collect();
    let blocked = app.model.blocked();
    match kit::versions(ui, &list, target, blocked) {
        None => {}
        Some(Chosen::All) => install(app, room, None),
        Some(Chosen::Later) => answer(app, room, target, UpdateAnswer::Later, false),
        Some(Chosen::One(place)) => {
            install(app, room, Some(versions.machines[place].machine.clone()));
        }
        Some(Chosen::Ask(place)) => ask_owner(app, ui, &versions.machines[place], target),
    }
}

/// On these machines, or on all of the Human's.
fn install(app: &mut App, room: &str, machine: Option<murmur_core::Label>) {
    let machines = machine.iter().cloned().collect();
    app.act_in(room, Action::Update(machine), Request::Update { machines });
}

fn answer(app: &mut App, room: &str, version: &str, answer: UpdateAnswer, is_new: bool) {
    let version = version.to_owned();
    app.act_in(
        room,
        Action::AnswerUpdate {
            version: version.clone(),
            answer,
            is_new,
        },
        Request::Updates(UpdateAsk::Answer { version, answer }),
    );
}

/// murmur tells the other Human as well. A word from this one helps.
fn ask_owner(app: &mut App, ui: &Ui, machine: &MachineVersion, target: &str) {
    let Some(human) = &machine.human else {
        return;
    };
    let name = &machine.machine;
    ui.ctx().copy_text(format!(
        "Please update murmur on {name} to {target}: press “Update all” in murmur there, or run \
         `murmur update`. Until then our agents' messages wait."
    ));
    let done = format!("Copied a message for {human}. murmur on {name} asks them too");
    app.notices.done(done, None);
    let key = (name.clone(), target.to_owned());
    app.board.asked_owners.insert(key);
}

/// Above every other view, because it holds up the rest.
pub fn bar(app: &mut App, ui: &mut Ui) -> bool {
    let open = app.inbox.open();
    let Some(Waiting::Versions { versions }) = open.first().map(|entry| &entry.what) else {
        return false;
    };
    let color = Palette::of(ui).update;
    kit::notice(ui, color, |ui| {
        kit::controls(ui, |ui| {
            kit::icon_in(ui, icons::ARROWS_CLOCKWISE, theme::ICON_LIST, color);
            kit::right(ui, |ui| {
                if ui
                    .add(Button::new("Look at it").primary().tip("O"))
                    .clicked()
                {
                    crate::keys::open_waiting(app, ui.ctx());
                }
                let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                ui.with_layout(across, |ui| {
                    kit::text(ui, title(versions), theme::bold(theme::BODY), None);
                });
            });
        });
    });
    true
}

/// On Home, where the card was from which the updates were started.
pub fn running(app: &mut App, ui: &mut Ui) {
    for entry in app.inbox.quiet().iter() {
        if let Waiting::Versions { versions: one } = &entry.what
            && one.running
        {
            versions(app, ui, &entry.room, one);
            ui.add_space(home::AFTER);
        }
    }
}

/// On Home, what waits for nobody: versions that were put off, and a new version
/// that can be installed.
pub fn part(app: &mut App, ui: &mut Ui) {
    for entry in app.inbox.quiet().iter() {
        let room = &entry.room;
        match &entry.what {
            Waiting::Versions { versions: one } if one.running => continue,
            Waiting::Versions { versions: one } if app.board.shows_versions => {
                versions(app, ui, room, one);
            }
            Waiting::Versions { versions } => {
                let color = Palette::of(ui).update;
                let line = title(versions);
                if waiting_line::row(ui, icons::ARROWS_CLOCKWISE, color, &line, None) {
                    app.board.shows_versions = true;
                }
            }
            Waiting::Update { notice } => new_version(app, ui, room, notice),
            _ => continue,
        }
        ui.add_space(home::AFTER);
    }
}

fn new_version(app: &mut App, ui: &mut Ui, room: &str, notice: &UpdateNotice) {
    let version = &notice.release.version;
    let names: Vec<_> = notice.machines.iter().map(|name| name.as_str()).collect();
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            kit::icon(ui, icons::DOWNLOAD_SIMPLE, theme::ICON_CARD, Tone::Accent);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let title = format!("murmur {} is there", one_line(version, 40));
                kit::text(ui, title, theme::bold(theme::BODY), None);
                let about = format!("For {}. Your agents keep running", names.join(", "));
                kit::details(ui, about);
            });
        });
        let notes = clean(&notice.release.notes);
        if !notes.trim().is_empty() {
            kit::well(ui).inner_margin(12.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                eframe::egui::ScrollArea::vertical()
                    .id_salt("release notes")
                    .min_scrolled_height(200.0)
                    .max_height(200.0)
                    .show(ui, |ui| kit::note(ui, notes.trim()));
            });
        }
        let blocked = app.model.blocked();
        ui.horizontal_wrapped(|ui| {
            let word = if names.len() > 1 {
                "Install everywhere"
            } else {
                "Install"
            };
            let button = Button::new(word).icon(icons::DOWNLOAD_SIMPLE).primary();
            if ui.add(button.blocked(blocked)).clicked() {
                install(app, room, None);
            }
            let later = Button::new("Later").tip("murmur asks again tomorrow");
            if ui.add(later.blocked(blocked)).clicked() {
                answer(app, room, version, UpdateAnswer::Later, true);
            }
            let skip = Button::new("Skip this version").bare();
            let skip = skip.tip("murmur tells you about the one after it");
            if ui.add(skip.blocked(blocked)).clicked() {
                answer(app, room, version, UpdateAnswer::Skip, true);
            }
        });
    });
}

/// One line, or several where that is too narrow.
fn line(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    match theme::is_small(ui) {
        true => ui.horizontal_wrapped(contents).inner,
        false => kit::controls(ui, contents),
    }
}

/// At the right, or in the next line where that is too narrow.
fn at_end(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    match theme::is_small(ui) {
        true => contents(ui),
        false => kit::right(ui, contents),
    }
}

/// Whether this machine looks for new versions by itself.
pub fn settings(app: &mut App, ui: &mut Ui, status: &murmur_proto::Status) {
    let own = status.machines.iter().find(|machine| machine.is_this);
    let own = own.map_or("this machine", |machine| machine.name.as_str());
    let blocked = app.model.blocked();
    line(ui, |ui| {
        kit::text(
            ui,
            "Look for new versions",
            theme::medium(theme::BODY),
            None,
        );
        let choices = [(true, icons::CHECK, "On"), (false, icons::PROHIBIT, "Off")];
        let now = !status.update_check_off;
        let chosen = kit::segmented(ui, &choices, Some(now));
        if let Some(enabled) = chosen.filter(|on| *on != now && blocked.is_none()) {
            let ask = UpdateAsk::Look { enabled };
            app.act(Action::LookForUpdates(enabled), Request::Updates(ask));
        }
        at_end(ui, |ui| {
            let look = Button::new("Look now").icon(icons::ARROWS_CLOCKWISE);
            if ui.add(look.blocked(blocked)).clicked() {
                app.act(Action::CheckUpdates, Request::Updates(UpdateAsk::Check));
            }
        });
    });
    kit::note(
        ui,
        format!(
            "Once a day, {own} asks GitHub which version is the newest. That says nothing about \
             you. Nothing is installed before you say so."
        ),
    );
}

/// What the answer about a version leads to.
pub fn answered(version: &str, answer: UpdateAnswer, is_new: bool) -> String {
    match answer {
        UpdateAnswer::Skip => format!("Skipped {version}"),
        UpdateAnswer::Later if is_new => "murmur asks again tomorrow".into(),
        UpdateAnswer::Later => "Not now. It stays on Home".into(),
    }
}

/// What a look for a new version found.
pub fn checked(reply: &Reply) -> String {
    match reply {
        Reply::Release { release: Some(new) } => {
            let version = one_line(&new.version, 40);
            format!("murmur {version} is there. See Home")
        }
        _ => "There is nothing newer".into(),
    }
}

/// Whether tasks are connected, and the way there.
pub fn plane(app: &mut App, ui: &mut Ui, status: &murmur_proto::Status) {
    let plane = status.plane.as_ref();
    line(ui, |ui| {
        match plane {
            Some(plane) => {
                super::plane_now::state(ui, plane);
                kit::faint(ui, format!("{}/{}", plane.address, plane.workspace));
            }
            None => {
                kit::badge(ui, icons::CIRCLE_DASHED, "Off", Tone::Plain);
            }
        }
        at_end(ui, |ui| {
            let is_on = plane.is_some();
            let mut buttons = vec![(View::Plane, if is_on { "Plane" } else { "Connect Plane" })];
            if is_on {
                // At the right they are drawn from the end.
                let place = if theme::is_small(ui) { 0 } else { 1 };
                buttons.insert(place, (View::Tasks, "Tasks"));
            }
            for (view, word) in buttons {
                let button = match view {
                    View::Tasks => Button::new(word).icon(view.icon()),
                    _ => Button::new(word),
                };
                if ui.add(button).clicked() {
                    app.go(view);
                }
            }
        });
    });
    kit::note(
        ui,
        match plane {
            Some(_) => {
                "Whether agents get tasks is set for each room, and the project for each agent."
            }
            None => {
                "Off until you connect it. The tasks are kept in Plane, a program for projects \
                 that you or your company runs. murmur shows you each step."
            }
        },
    );
}
