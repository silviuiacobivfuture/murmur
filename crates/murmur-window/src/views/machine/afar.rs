//! What can be set on a machine from here, also if it is another one: what it lets the
//! others do, how it tells the Human, what it keeps, its keys, rooms and network, and how
//! it is repaired.

use eframe::egui::Ui;
use murmur_core::Popups;
use murmur_proto::{
    Allowed, Area, ControlAsk, LocalAsk, MachineInfo, MachineSettings, Request, RouteAsk, UpdateAsk,
};

use super::super::start_windows;
use super::{
    afar_more::{desktop, nets, rooms, tasks},
    settings::{buttons, choice, row},
    title,
};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Button},
    machines::afar::Change,
    manage::Kept,
    overlays::{
        Overlay,
        accept::Accept,
        afar::{AfarEdit, What},
        ask_first::AskFirst,
        failure_lines,
        folders::Folders,
        permit, pin,
    },
    text,
    theme::Tone,
    views::{humans, machines::NARROW},
};

/// What the Human pressed.
pub(super) enum Wish {
    Set(Request, &'static str),
    /// The same in one room of that machine.
    In(String, Request, &'static str),
    Edit(What),
    /// The machine enters the room of an invitation.
    Accept,
    /// Somebody else comes into the room that is shown.
    Invite,
    /// Where the accounts in Plane are.
    Plane,
}

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let Some(known) = app.gauges(machine.id) else {
        return;
    };
    let afar = &known.afar;
    if let Some(failure) = afar.failure.clone() {
        failure_lines(ui, &failure);
        if ui.add(Button::new("Try again")).clicked() {
            app.look_settings(machine.id);
        }
        return;
    }
    let Some(settings) = afar.settings.clone() else {
        kit::note(ui, "Asking the machine");
        return;
    };
    let (said, checks) = (afar.said.clone(), afar.checks.clone());
    open_for(app, ui, machine, &settings);
    if !app.may_set(machine.id) {
        let words = "You see its settings. To change one, allow your other machines first.";
        kit::note(ui, words);
    }
    let mut wish = None;
    let mut set = |one: Option<Wish>| wish = one.or(wish.take());
    set(usual(ui, machine.name.as_str(), &settings));
    set(kept(ui, &settings));
    if let Some(local) = &settings.local {
        set(desktop(ui, local));
    }
    if let Some(failure) = &settings.local_problem {
        failure_lines(ui, failure);
    }
    title(ui, "Its router");
    let id = format!("router of {}", machine.name);
    let ask = super::super::tuning::router(app, ui, &id, &settings.router);
    let done = "The router there uses another model or effort";
    set(ask.map(|ask| Wish::Set(Request::Route(ask), done)));
    set(rooms(app, ui, &settings));
    set(tasks(app, ui, machine));
    set(nets(ui, &settings));
    ui.add_space(8.0);
    title(ui, "Check and repair");
    set(repair(ui));
    if !said.trim().is_empty() {
        kit::note(ui, text::clean(&said));
    }
    for one in checks.iter().flatten() {
        let (glyph, tone) = match one.level.as_str() {
            "ok" => (icons::CHECK_CIRCLE, Tone::Good),
            "warning" => (icons::WARNING, Tone::Warn),
            _ => (icons::WARNING_CIRCLE, Tone::Bad),
        };
        kit::badge(ui, glyph, &text::one_line(&one.name, 60), tone);
        let fix = one.fix.as_ref().map(|fix| format!("Fix: {fix}"));
        let more: Vec<_> = [Some(one.found.clone()), one.lost.clone(), fix]
            .into_iter()
            .flatten()
            .collect();
        kit::note(ui, text::clean(&more.join(". ")));
    }
    match wish.filter(|_| app.may_now()) {
        Some(Wish::Set(request, done)) => set_there(app, machine, None, request, done),
        Some(Wish::In(room, request, done)) => set_there(app, machine, Some(room), request, done),
        Some(Wish::Invite) => humans::invite_somebody(app),
        Some(_) if !app.may_set(machine.id) => permit::open(app, &machine.name, Area::Control),
        Some(Wish::Edit(what)) => {
            let edit = AfarEdit::new(machine.name.clone(), machine.is_this, what);
            app.overlay = Some(Overlay::Afar(Box::new(edit)));
        }
        Some(Wish::Accept) => {
            let accept = match machine.is_this {
                true => Accept::new(app.model.status.as_deref()),
                false => Accept::on(machine.name.clone()),
            };
            pin::before(app, Overlay::Accept(accept));
        }
        Some(Wish::Plane) => app.go(View::Plane),
        None => {}
    }
}

pub(super) fn set_there(
    app: &mut App,
    machine: &MachineInfo,
    room: Option<String>,
    request: Request,
    done: &'static str,
) {
    app.set_there(Change {
        machine: machine.name.clone(),
        room,
        request,
        done,
    });
}

/// One yes for all of it, and below it each part alone.
fn open_for(app: &mut App, ui: &mut Ui, machine: &MachineInfo, settings: &MachineSettings) {
    title(ui, "What your other machines may do here");
    let blocked = app.model.blocked();
    let parts = [
        (Area::Control, "Change its settings", settings.control),
        (Area::Starts, "Start agents", settings.starts),
        (Area::Ssh, "Open a terminal", settings.ssh),
    ];
    let closed: Vec<_> = parts.iter().filter(|one| one.2 != Allowed::Yes).collect();
    if !closed.is_empty() {
        let parts: Vec<_> = closed.iter().map(|one| one.0).collect();
        let allow = Button::new("Allow it with one yes").icon(icons::LOCK_OPEN);
        if ui.add(allow.primary().blocked(blocked)).clicked() {
            permit::open_for(app, &machine.name, &parts);
        }
    }
    for (part, name, allowed) in parts {
        let (word, about) = match allowed {
            Allowed::Yes => ("Forbid", "Allowed"),
            Allowed::Paused => ("Allow again", "Paused, because the PIN of the room changed"),
            Allowed::No => ("Allow", "Not allowed"),
        };
        let named = format!("{word}: {name}");
        let button = Button::new(word).named(&named).blocked(blocked);
        if row(ui, name, about, |ui| ui.add(button).clicked()) {
            match allowed {
                Allowed::Yes => app.overlay = Some(forbid(machine, part, name)),
                _ => permit::open(app, &machine.name, part),
            }
        }
    }
    let show = Button::new("Show").named("Show: Folders for new agents");
    let about = "See and remove those that you allowed.";
    if settings.starts == Allowed::Yes
        && row(ui, "Folders for new agents", about, |ui| {
            ui.add(show.blocked(blocked)).clicked()
        })
    {
        let sheet = Box::new(Folders::new(machine.name.clone()));
        pin::before(app, Overlay::Folders(sheet));
    }
    ui.add_space(8.0);
}

pub(super) fn forbid(machine: &MachineInfo, part: Area, name: &str) -> Overlay {
    let ask = ControlAsk::Permit {
        machine: machine.name.clone(),
        allowed: false,
        parts: vec![part],
        folders: None,
        password: None,
    };
    let action = Action::Afar {
        machine: machine.name.clone(),
        done: "Not allowed any more",
        again: None,
    };
    let machine = &machine.name;
    let lines = vec![
        format!("“{name}” on {machine} then needs somebody at {machine}, or a new yes."),
        "What is open now ends, except SSH connections. Those go on until you close them.".into(),
    ];
    let title = format!("Forbid this on {machine}?");
    Overlay::AskFirst(Box::new(AskFirst {
        effects: Some(("Good to know:".into(), lines)),
        ..AskFirst::new(title, "Forbid", action, Request::Control(ask))
    }))
}

pub(in crate::views) const ON_OFF: [(bool, &str); 2] = [(true, "On"), (false, "Off")];

/// Settings with few choices.
fn usual(ui: &mut Ui, machine: &str, now: &MachineSettings) -> Option<Wish> {
    let mut wish = None;
    let popups = [
        (Popups::Simple, "Simple"),
        (Popups::Buttons, "With buttons"),
        (Popups::Off, "Off"),
    ];
    if let Some(popups) = choice(ui, "Notifications", now.popups.about(), &popups, now.popups) {
        wish = Some(Wish::Set(
            Request::SetPopups { popups },
            "Notifications changed",
        ));
    }
    let about = "It asks GitHub once a day which version is the newest.";
    let name = "Look for new versions";
    if let Some(enabled) = choice(ui, name, about, &ON_OFF, now.update_check) {
        let request = Request::Updates(UpdateAsk::Look { enabled });
        wish = Some(Wish::Set(request, "Setting changed"));
    }
    if let Some(request) = start_windows::of_machine(ui, machine, now) {
        wish = Some(Wish::Set(request, "Setting changed"));
    }
    let about = "For a message without an address. Off: only if murmur is not sure.";
    let name = "Always show me who gets it";
    if let Some(always_ask) = choice(ui, name, about, &ON_OFF, now.always_ask) {
        let request = Request::Route(RouteAsk::Set { always_ask });
        wish = Some(Wish::Set(request, "Setting changed"));
    }
    let about = "Better on poor connections, and not proven yet.";
    if let Some(enabled) = choice(ui, "Faster sending", about, &ON_OFF, now.fast_sending) {
        wish = Some(Wish::Set(
            Request::SetFastSending { enabled },
            "Setting changed",
        ));
    }
    let about = now.page.as_deref().map_or("Not served", |_| "Served there");
    if let Some(enabled) = choice(ui, "Web page", about, &ON_OFF, now.page.is_some()) {
        wish = Some(Wish::Set(Request::SetWeb { enabled }, "Web page changed"));
    }
    wish
}

/// What it keeps, and what new rooms there begin with.
fn kept(ui: &mut Ui, now: &MachineSettings) -> Option<Wish> {
    let mut wish = None;
    let change = |ui: &mut Ui, name: &str, about: &str, word: &str| {
        let named = format!("{word}: {name}");
        row(ui, name, about, |ui| {
            ui.add(Button::new(word).named(&named)).clicked()
        })
    };
    let (limits, files) = (now.storage.limits, now.storage.files);
    let of = |limit: Option<u32>, what: &str| match limit {
        Some(limit) => format!("the newest {limit} {what}"),
        None => format!("all {what}"),
    };
    let about = format!(
        "Keeps {} for each agent, and {}",
        of(limits.messages, "messages"),
        of(limits.clips, "clips")
    );
    if change(ui, "History", &about, "Change") {
        wish = Some(Wish::Edit(What::History(limits)));
    }
    let used = text::size(now.storage.received);
    let about = format!("{used} of {} used for files", text::size(files.space));
    if change(ui, "Files of other machines", &about, "Change") {
        wish = Some(Wish::Edit(What::Files(files)));
    }
    for (kept, is_set) in [
        (Kept::Password, now.default_password),
        (Kept::Pin, now.default_pin),
    ] {
        // Until 0.6. It counts for nothing now, and can only go.
        if kept == Kept::Password {
            let name = "Default password for new rooms";
            if is_set && change(ui, name, kept.about(), "Remove") {
                wish = Some(Wish::Edit(What::RemoveDefault(kept)));
            }
            continue;
        }
        let name = format!("Default {} for new rooms", kept.word());
        let about = if is_set { "Set" } else { "Not set" };
        let word = if is_set { "Change" } else { "Set" };
        let all = [
            (word, format!("{word}: {name}")),
            ("Remove", format!("Remove: {name}")),
        ];
        let shown = if is_set { &all[..] } else { &all[..1] };
        match buttons(ui, &name, about, shown) {
            Some(0) => wish = Some(Wish::Edit(What::Default(kept, is_set))),
            Some(_) => wish = Some(Wish::Edit(What::RemoveDefault(kept))),
            None => {}
        }
    }
    wish
}

fn repair(ui: &mut Ui) -> Option<Wish> {
    let mut wish = None;
    let all = [
        ("Look for problems", LocalAsk::Check, "Checked"),
        ("Repair", LocalAsk::Repair, "Repaired what needs no answer"),
        ("Restart murmur", LocalAsk::Restart, "murmur starts again"),
        ("Version before", LocalAsk::Rollback, "Going back"),
    ];
    let beside = if ui.available_width() < NARROW {
        2
    } else {
        all.len()
    };
    for some in all.chunks(beside) {
        ui.horizontal(|ui| {
            for (word, ask, done) in some {
                if ui.add(Button::new(word)).clicked() {
                    wish = Some(Wish::Set(Request::Local(ask.clone()), done));
                }
            }
        });
    }
    wish
}
