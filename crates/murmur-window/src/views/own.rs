//! The one password of the Human, and the machines that take it, as part of the settings.
//! The PIN of a room is on the page of that room.

use eframe::egui::Ui;
use murmur_proto::{Guessed, LoginInfo, Status};

use super::room_state::{line, wrong};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Entry},
    overlays::{backup::What as Lost, login, own::What, room::What as Edit},
    own::{self, Own},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(info) = own::login(Some(status)) else {
        kit::note(ui, "This machine does not know it yet.");
        return;
    };
    kit::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        password(app, ui, info);
        waits(app, ui, info);
        machines(app, ui, info);
    });
}

fn password(app: &mut App, ui: &mut Ui, info: &LoginInfo) {
    let blocked = app.model.blocked().map(ToOwned::to_owned);
    let (glyph, word, tone) = match (info.has_password, info.logged_in) {
        (false, _) => (icons::LOCK_OPEN, "None yet", Tone::Warn),
        (true, false) => (icons::LOCK, "You are not logged in", Tone::Plain),
        (true, true) => (icons::CHECK, "You are logged in", Tone::Good),
    };
    line(
        ui,
        "Password",
        |ui| {
            kit::badge(ui, glyph, word, tone);
        },
        |ui| {
            if !info.has_password {
                let choose = Button::new("Choose one").named("Choose your murmur password");
                let choose = choose.primary().blocked(blocked.as_deref());
                if ui.add(choose).clicked() {
                    app.edit_room(Edit::Password);
                }
                return;
            }
            changes(app, ui, info, blocked.as_deref());
            let log_in = Button::new("Log in").primary().blocked(blocked.as_deref());
            if !info.logged_in && ui.add(log_in).clicked() {
                login::hold(&mut app.overlay, None, "");
            }
        },
    );
    if !info.has_password {
        wrong(
            ui,
            "You were only invited to rooms so far. A password makes your machines one group, and \
             lets you have rooms of your own.",
        );
    }
}

/// What can be done with the password, behind one button.
fn changes(app: &mut App, ui: &mut Ui, info: &LoginInfo, blocked: Option<&str>) {
    let entry = |glyph, name, about, blocked| Entry {
        glyph,
        name,
        about,
        blocked,
    };
    let out = (!info.logged_in).then_some("You are not logged in in this window");
    let entries = [
        entry(
            icons::LOCK,
            "Change the password",
            "You type the one of now first.",
            blocked,
        ),
        entry(
            icons::CLOCK,
            "Forgot the password",
            "A new one counts after 24 hours.",
            blocked,
        ),
        entry(
            icons::SIGN_OUT,
            "Log out",
            "Only in this window.",
            blocked.or(out),
        ),
        entry(
            icons::SIGN_OUT,
            "Log out everywhere",
            "In each terminal and window of this machine.",
            blocked,
        ),
    ];
    let open = Button::new("Change")
        .opens()
        .named("Change the password, or log out");
    let open = ui.add(open.blocked(blocked));
    match kit::actions(&open, &entries) {
        Some(0) => app.edit_room(Edit::Password),
        Some(1) => app.open_own(What::Forgot),
        Some(2) => app.log_out(false),
        Some(3) => app.log_out(true),
        _ => {}
    }
}

/// What the Human should know without asking, as a title and what to do. the Inbox leads here
/// for each.
pub fn problems(status: &Status) -> Vec<(String, String)> {
    let Some(info) = own::login(Some(status)) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for one in &info.forgotten {
        all.push((
            format!("A new password was chosen on {}", one.machine),
            format!(
                "It counts from {}. If that was not you, stop it.",
                text::exact(one.counts_at)
            ),
        ));
    }
    if info.is_behind {
        all.push((
            "Your password changed on another machine".into(),
            "Enter the one from before the change here.".into(),
        ));
    }
    for machine in &info.others {
        all.push((
            format!("{machine} has another password"),
            "Your machines should have one together.".into(),
        ));
    }
    if let Some(one) = &info.guessed {
        all.push((guess_title(one), guess_from(one)));
    }
    all
}

fn guess_title(one: &Guessed) -> String {
    format!("Somebody tries passwords on {}", one.machine)
}

fn guess_from(one: &Guessed) -> String {
    let at = text::exact(one.at);
    format!("The last wrong one came from {} at {at}.", one.from)
}

fn waits(app: &mut App, ui: &mut Ui, info: &LoginInfo) {
    let blocked = app.model.blocked().map(ToOwned::to_owned);
    let one = |ui: &mut Ui, title: String, about: &str, word: &str| {
        kit::badge(ui, icons::WARNING, &title, Tone::Warn);
        ui.add_space(4.0);
        kit::note(ui, about);
        ui.add_space(8.0);
        let pressed = kit::controls(ui, |ui| {
            let button = Button::new(word).blocked(blocked.as_deref());
            ui.add(button).clicked()
        });
        ui.add_space(12.0);
        pressed
    };
    let mut is_stopped = false;
    for waiting in &info.forgotten {
        let title = format!("A new password was chosen on {}", waiting.machine);
        let about = format!(
            "It counts from {}. Until then the one of now stays. If you did not do that, or if \
             you remember the old one, stop it.",
            text::exact(waiting.counts_at)
        );
        is_stopped |= one(ui, title, &about, "Stop it");
    }
    let mut enters = false;
    if info.is_behind {
        let title = "Your password changed on another machine";
        let about = "This machine was off then, and cannot know if that was you. Enter the password from before \
                     the change here, and it takes the new one.";
        enters = one(ui, title.into(), about, "Enter it");
    }
    let mut joins = false;
    for machine in &info.others {
        let title = format!("{machine} has another password");
        let about = format!(
            "Your machines should have one together. This machine can take the one of {machine}. \
             Or do the same there, if the one of here is right."
        );
        joins |= one(ui, title, &about, "Take its password");
    }
    if let Some(guessed) = &info.guessed {
        let about = format!(
            "{} Each further one has to wait longer. If it was none of your machines, take that \
             computer off your network.",
            guess_from(guessed)
        );
        kit::badge(ui, icons::WARNING, &guess_title(guessed), Tone::Warn);
        ui.add_space(4.0);
        kit::note(ui, &about);
        ui.add_space(12.0);
    }
    if is_stopped {
        let ask = murmur_proto::Request::Login(murmur_proto::LoginAsk::Stop);
        app.act(crate::action::Action::Own(Own::Stop), ask);
    } else if enters {
        login::hold(&mut app.overlay, None, "");
    } else if joins {
        app.open_own(What::Find);
    }
}

fn machines(app: &mut App, ui: &mut Ui, info: &LoginInfo) {
    let blocked = app.model.blocked().map(ToOwned::to_owned);
    let blocked = blocked.as_deref();
    let (mut remove, mut lost) = (None, None);
    if !info.machines.is_empty() {
        ui.add_space(8.0);
        kit::text(ui, "Your machines", theme::medium(theme::BODY), None);
    }
    for machine in &info.machines {
        let (word, tone) = match (machine.is_this, machine.online) {
            (true, _) => ("This machine", Tone::Accent),
            (false, true) => ("Online", Tone::Good),
            (false, false) => ("Offline", Tone::Plain),
        };
        let glyph = match machine.online || machine.is_this {
            true => icons::DESKTOP,
            false => icons::WIFI_SLASH,
        };
        line(
            ui,
            machine.name.as_str(),
            |ui| {
                kit::badge(ui, glyph, word, tone);
            },
            |ui| {
                if machine.is_this {
                    return;
                }
                let name = format!("Remove {} everywhere", machine.name);
                let button = Button::new("Remove").named(&name).blocked(blocked);
                if ui.add(button).clicked() {
                    remove = Some(What::Remove(machine.name.clone()));
                }
                let name = format!("This machine is lost: {}", machine.name);
                let button = Button::new("Lost").named(&name).blocked(blocked);
                if ui.add(button).clicked() {
                    lost = Some(Lost::Lost(machine.name.clone()));
                }
            },
        );
    }
    if let Some(what) = remove {
        app.open_own(what);
    } else if let Some(what) = lost {
        app.open_backup(what);
    }
    ui.add_space(8.0);
    kit::controls(ui, |ui| {
        let none = (!info.has_password).then_some("Choose a password first");
        let rooms = Button::new("Choose rooms").named("Choose the rooms of this machine");
        if ui.add(rooms.blocked(blocked.or(none))).clicked() {
            app.open_own(What::Rooms);
        }
        let find = Button::new("Find my other machines").blocked(blocked);
        if ui.add(find).clicked() {
            app.open_own(What::Find);
        }
    });
    ui.add_space(4.0);
    kit::note(
        ui,
        "To add a machine, install murmur there and run `murmur setup`. It asks for your password.",
    );
}
