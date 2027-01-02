//! More of what can be set on a machine from here: its keys, rooms and network, and what
//! waits until it is back.

use eframe::egui::Ui;
use murmur_proto::{
    AtLogin, ControlAsk, LocalAsk, LocalKey, LocalPlace, MachineInfo, MachineSettings, Request,
    WaitingChange,
};

use super::{
    afar::{ON_OFF, Wish},
    settings::{buttons, choice, row},
    title,
};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Entry},
    overlays::{afar::What, failure_lines},
    text,
    views::on_screen::{self, Asked},
};

/// Whether murmur is there after the machine was off. What does that on a system can be
/// missing, and then the reason is shown.
fn at_login(ui: &mut Ui, now: &AtLogin) -> Option<Wish> {
    let name = "Start murmur at login";
    if let Some(problem) = &now.problem {
        row(ui, name, "This machine cannot do it", |_| {});
        failure_lines(ui, problem);
        return None;
    }
    let about = "If this is off, the machine is away after a restart until you start murmur there.";
    let enabled = choice(ui, name, about, &ON_OFF, now.enabled)?;
    let done = match enabled {
        true => "murmur now starts at login",
        false => "murmur does not start at login any more",
    };
    let ask = LocalAsk::AtLogin { enabled };
    Some(Wish::Set(Request::Local(ask), done))
}

/// What the program there keeps: the keys, the badge and the window for new agents.
pub(super) fn desktop(ui: &mut Ui, now: &LocalPlace) -> Option<Wish> {
    let mut wish = now.at_login.as_ref().and_then(|now| at_login(ui, now));
    let as_wish = |asked: Asked| asked.map(|(request, done)| Wish::Set(request, done));
    let program = now.terminal.as_deref();
    let program = program.map(|name| text::one_line(name, 60));
    let program = program.unwrap_or_else(|| "murmur finds one".into());
    let name = "Program for new agents";
    let is_pressed = row(ui, name, &program, |ui| {
        let change = Button::new("Change").named("Change: Program for new agents");
        ui.add(change).clicked()
    });
    if is_pressed {
        wish = Some(Wish::Edit(What::Terminal));
    }
    let mut typed = None;
    wish = as_wish(hotkeys(ui, now, &mut typed)).or(wish);
    if let Some(keys) = typed {
        wish = Some(Wish::Edit(What::Keys(keys)));
    }
    ui.add_space(8.0);
    title(ui, "On its screen");
    let mut set = |asked: Asked| wish = as_wish(asked).or(wish.take());
    set(on_screen::badge(ui, now));
    if let Some(screen) = &now.screen {
        on_screen::problem(ui, screen);
        set(on_screen::progress(ui, screen));
        set(on_screen::style(ui, screen));
        set(on_screen::places(ui, screen));
    }
    wish
}

/// Which keys there are, whether they work, and what can be done about them. `typed` gets
/// the keys of now if the Human wants other ones.
pub(in crate::views) fn hotkeys(
    ui: &mut Ui,
    now: &LocalPlace,
    typed: &mut Option<Vec<LocalKey>>,
) -> Asked {
    let local = |ask, done| Some((Request::Local(ask), done));
    let mut wish = None;
    let Some(keys) = &now.keys else {
        row(ui, "Hotkeys", "There is no desktop on this machine", |_| {});
        return wish;
    };
    let about = match (keys.installed, keys.loaded) {
        (false, _) => "Not set up".to_owned(),
        (true, Some(false)) => "Set up, but the desktop does not use them".into(),
        (true, _) => {
            let all = keys
                .keys
                .iter()
                .map(|one| format!("{} {}", one.action, one.keys));
            text::one_line(&all.collect::<Vec<_>>().join(", "), 200)
        }
    };
    let set_up = LocalAsk::InstallKeys {
        copy: None,
        add: None,
        paste: None,
        window: None,
    };
    let word = if keys.installed { "Repair" } else { "Set up" };
    let test = "Test the hotkeys: somebody presses them there in the next 20 seconds";
    let all = [
        (word, format!("{word} the hotkeys")),
        ("Change", "Change the hotkeys".to_owned()),
        ("Test", test.to_owned()),
        ("Remove", "Remove the hotkeys".to_owned()),
    ];
    let shown = if keys.installed { &all[..] } else { &all[..2] };
    match buttons(ui, "Hotkeys", &about, shown) {
        Some(0) => wish = local(set_up, "Hotkeys set up"),
        Some(1) if keys.installed => *typed = Some(keys.keys.clone()),
        Some(1) => *typed = Some(Vec::new()),
        Some(2) => wish = local(LocalAsk::TestKeys { seconds: 20 }, "Hotkeys tested"),
        Some(_) => wish = local(LocalAsk::RemoveKeys, "Hotkeys removed"),
        None => {}
    }
    if let Some(screen) = &now.screen {
        wish = on_screen::paste(ui, screen).or(wish);
        wish = on_screen::streams(ui, screen).or(wish);
    }
    if keys.second {
        kit::note(
            ui,
            "Both sets of keys work. The second set is for a Moonlight stream.",
        );
    }
    if let Some(about) = &keys.stream {
        kit::note(ui, about);
    }
    if let Some(problem) = &keys.problem {
        failure_lines(ui, problem);
    }
    wish
}

pub(super) fn rooms(app: &App, ui: &mut Ui, now: &MachineSettings) -> Option<Wish> {
    let mut wish = None;
    ui.add_space(8.0);
    title(ui, "Rooms");
    let guest = app.model.guest();
    for room in &now.rooms {
        let count = text::plural(room.machines as u64, "machine", "machines");
        let about = match room.is_shared {
            true => format!("{count}. This room"),
            false => count,
        };
        let entry = |glyph, name, about| Entry {
            glyph,
            name,
            about,
            blocked: None,
        };
        let invite = Entry {
            blocked: guest.as_deref(),
            ..entry(
                icons::USER_PLUS,
                "Invite somebody",
                "With their own machines and agents.",
            )
        };
        let mut entries = vec![
            entry(icons::PENCIL_SIMPLE, "Rename", "On all of its machines."),
            entry(icons::X, "Leave", "You see first what is lost."),
        ];
        // An invitation is made by a machine in the room, and this one is in the shared one.
        if room.is_shared {
            entries.push(invite);
        }
        let chosen = row(ui, room.name.as_str(), &about, |ui| {
            kit::action_menu(
                ui,
                &room.id,
                &format!("More for the room {}", room.name),
                &entries,
            )
        });
        match chosen {
            Some(0) => {
                let what = What::RenameRoom(room.id.clone(), room.name.clone());
                wish = Some(Wish::Edit(what));
            }
            Some(2) => wish = Some(Wish::Invite),
            Some(_) => wish = Some(Wish::In(room.id.clone(), Request::Leave, "Left the room")),
            None => {}
        }
    }
    // It can come into each room of the Human that it is not in yet.
    let status = app.model.status.as_ref();
    let own = status.into_iter().flat_map(|status| &status.rooms);
    let is_there = |id: &str| now.rooms.iter().any(|room| room.id == id);
    let own: Vec<_> = own.filter(|one| one.is_own && !is_there(&one.id)).collect();
    kit::several(ui, |ui| {
        if ui.add(Button::new("New room").icon(icons::PLUS)).clicked() {
            wish = Some(Wish::Edit(What::NewRoom(now.default_password)));
        }
        if !own.is_empty() {
            let names: Vec<_> = own
                .iter()
                .map(|room| (room.name.to_string(), String::new()))
                .collect();
            let select = kit::Select {
                id: "bring to room",
                name: "Add this machine to another room",
                word: "Add to a room",
                blocked: None,
            };
            if let Some(index) = select.show(ui, &names, None) {
                let room = own[index];
                wish = Some(Wish::Edit(What::Bring(room.id.clone(), room.name.clone())));
            }
        }
        let accept = Button::new("Accept an invitation").icon(icons::SIGN_IN);
        if ui.add(accept).clicked() {
            wish = Some(Wish::Accept);
        }
    });
    wish
}

/// The key of Plane, once the room has tasks or a Plane. It gets to each machine by itself.
pub(super) fn tasks(app: &App, ui: &mut Ui, machine: &MachineInfo) -> Option<Wish> {
    let status = app.model.status.as_ref()?;
    if status.plane.is_none() && !status.settings.tasks || app.model.guest().is_some() {
        return None;
    }
    let keepers = status.plane.iter().flat_map(|plane| &plane.keepers);
    let has_key = keepers.into_iter().any(|one| *one == machine.name.as_str());
    let about = match has_key {
        true => "It is on this machine",
        false => "Not yet. It comes by itself from your other machines",
    };
    ui.add_space(8.0);
    title(ui, "Tasks");
    let is_pressed = row(ui, "Key of Plane", about, |ui| {
        ui.add(Button::new("Open Plane")).clicked()
    });
    is_pressed.then_some(Wish::Plane)
}

pub(super) fn nets(ui: &mut Ui, now: &MachineSettings) -> Option<Wish> {
    let nets = now.nets.as_ref()?;
    let mut wish = None;
    ui.add_space(8.0);
    title(ui, "Network");
    if nets.trusted.is_empty() {
        kit::note(
            ui,
            "No net is trusted yet, so this machine stays where it is.",
        );
    }
    for net in &nets.trusted {
        let is_active = nets.active.as_ref() == Some(&net.id);
        let is_found = nets
            .found
            .iter()
            .any(|one| one.trusted.as_ref() == Some(&net.name));
        let about = match (is_active, is_found) {
            (true, _) => "In use",
            (_, true) => "It can move there",
            _ => "It is not logged in there",
        };
        let name = net.name.as_str();
        row(ui, name, about, |ui| {
            let named = format!("Move to {name}");
            let go = Button::new("Move").named(&named);
            if !is_active && is_found && ui.add(go).clicked() {
                wish = Some(Wish::Edit(What::Net(net.name.clone())));
            }
        });
    }
    wish
}

/// What the machine gets once it is back.
pub(super) fn waiting(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let status = app.model.status.clone();
    let all = status.iter().flat_map(|status| &status.waiting);
    let all: Vec<_> = all.filter(|one| one.machine == machine.name).collect();
    if all.is_empty() {
        return;
    }
    title(ui, "Waits until it is back");
    for one in all {
        let since = format!("Since {}", text::when(one.since, text::now()));
        let about = match one.needs_pin {
            true => format!("{since}. Change it once more: murmur does not have the PIN any more"),
            false => since,
        };
        let is_back = row(ui, words(one), &about, |ui| {
            ui.add(Button::new("Take back")).clicked()
        });
        if let Some(problem) = &one.problem {
            failure_lines(ui, problem);
        }
        if is_back {
            let action = Action::Afar {
                machine: machine.name.clone(),
                done: "Taken back",
                again: None,
            };
            let ask = ControlAsk::TakeBack { id: one.id.clone() };
            app.act(action, Request::Control(ask));
        }
    }
    ui.add_space(8.0);
}

fn words(change: &WaitingChange) -> &'static str {
    match &change.change {
        Request::SetPopups { .. } => "Notifications",
        Request::SetLimits { .. } => "What it keeps",
        Request::SetFileLimits { .. } => "Space for files",
        Request::SetFastSending { .. } => "Faster sending",
        Request::Updates(_) => "Look for new versions",
        Request::Route(_) => "Messages without an address",
        Request::Local(LocalAsk::Screen { .. }) => "Boxes and card on its screen",
        Request::Local(LocalAsk::Terminal { .. }) => "Program for new agents",
        Request::Local(_) => "Badge beside the pointer",
        Request::Arrange(_) => "An agent moves to another room",
        _ => "A change",
    }
}
