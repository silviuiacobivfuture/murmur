//! The page itself: which machine serves it, and which devices signed in there.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::Label;
use murmur_proto::{
    MachineInfo, PageAsk, PageInfo, PageMachine, PhoneId, Request, RoleFacts, SignIn, Status,
};

use super::cards;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select},
    overlays::{self, Next},
    text,
    theme::{self, Palette},
};

/// What a machine said about its page and its leads, if that still holds.
pub fn facts(machine: &MachineInfo) -> Option<&RoleFacts> {
    let facts = machine.facts.as_ref().filter(|_| machine.online)?;
    facts.roles.as_ref()
}

/// The machines of this Human.
pub fn own(status: &Status) -> impl Iterator<Item = &MachineInfo> {
    status.machines.iter().filter(|machine| !machine.is_foreign)
}

/// Where the page is now, on this machine or on another one.
pub fn address(status: &Status) -> Option<&String> {
    status.web.as_ref().or(status.roles.page_url.as_ref())
}

/// Devices that signed in, until the Human says something about each.
pub fn new_devices(status: &Status) -> &[SignIn] {
    let page = status.roles.page.as_ref();
    page.map_or(&[], |page| page.new.as_slice())
}

pub fn device_title(one: &SignIn) -> String {
    format!("{} signed in on the page", one.name)
}

pub fn device_about(one: &SignIn) -> String {
    let when = text::when(one.at, text::now());
    format!("{when}, from {}. If that was not you, end it.", one.from)
}

/// Closes by itself once the Human has said something about it, on any screen.
pub fn device(app: &mut App, ui: &mut Ui, device: PhoneId) -> Next {
    let status = app.model.status.clone();
    let all = status.as_deref().map_or(&[][..], new_devices);
    let Some(one) = all.iter().find(|one| one.device == device) else {
        return Next::Close;
    };
    if overlays::title(ui, &device_title(one)) {
        return Next::Close;
    }
    let SignIn {
        name,
        from,
        machine,
        ..
    } = one;
    let when = text::when(one.at, text::now());
    kit::note(
        ui,
        format!(
            "Somebody typed the password of murmur on it {when}, at the address of {machine}. It \
             came from {from}. It can see and do what you can on the page."
        ),
    );
    let sending = app.is_pending(|action| match action {
        Action::Page(PageAsk::Known { device: other }) => *other == device,
        Action::Revoke(other) => other == name,
        _ => false,
    });
    let sending = sending.then_some("Your answer is on its way");
    let blocked = app.model.blocked().or(sending);
    let known = Button::new("That was me")
        .icon(icons::CHECK)
        .primary()
        .blocked(blocked);
    if cards::press(ui, known, "The notice goes on all your machines.") {
        let ask = PageAsk::Known { device };
        app.act(Action::Page(ask.clone()), Request::Page(ask));
    }
    let stranger = Button::new("That was not me")
        .icon(icons::X)
        .danger()
        .blocked(blocked);
    let about = format!(
        "It ends {name} at once. Then choose a new password, because somebody knows the one of \
         now."
    );
    if cards::press(ui, stranger, &about) {
        // Somebody knows the password, so ending the device is not enough.
        app.open_password(ui.ctx());
        let phone = name.clone();
        app.act(
            Action::Revoke(phone.clone()),
            Request::RevokePhone { phone },
        );
    }
    Next::Stay
}

fn about(page: &PageInfo, one: &PageMachine) -> &'static str {
    if one.never {
        "You do not want the page there"
    } else if !one.online {
        "Offline"
    } else if page.machine.as_ref() == Some(&one.name) {
        "Serves the page now"
    } else if one.able {
        "Can serve the page"
    } else {
        "Its page cannot start. Run `murmur fix` there"
    }
}

/// Which machine serves the page, and which may.
pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(page) = status.roles.page.as_ref().filter(|page| page.on) else {
        return;
    };
    let busy = app.is_pending(|action| matches!(action, Action::Page(_)));
    let blocked = app.model.blocked().or(busy.then_some("Already changing"));
    served_by(app, ui, page, blocked);
    kit::note(
        ui,
        "One of your machines serves the page for all of them. If it is gone, another one takes \
         over in about 10 seconds. An open page goes there by itself, with what you wrote.",
    );
    if let Some(why) = page.nobody() {
        kit::note(ui, why);
    }
    if page.machines.len() > 1 {
        for one in &page.machines {
            may(app, ui, page, one, blocked);
        }
    }
    addresses(ui, page);
}

fn served_by(app: &mut App, ui: &mut Ui, page: &PageInfo, blocked: Option<&str>) {
    let fit: Vec<_> = page.machines.iter().filter(|one| !one.never).collect();
    let mut options = vec![(
        "murmur picks".to_owned(),
        "It takes one that is always on, if there is one.".to_owned(),
    )];
    options.extend(
        fit.iter()
            .map(|one| (one.name.to_string(), about(page, one).to_owned())),
    );
    let picked = page.picked.as_ref();
    let place = fit.iter().position(|one| Some(&one.name) == picked);
    let current = place.map_or(0, |place| place + 1);
    let word = options[current].0.clone();
    let mut chosen = None;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let menu = Select {
                id: "page machine",
                name: "Machine that serves the page",
                word: &word,
                blocked,
            };
            chosen = menu.show(ui, &options, Some(current));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Served by", theme::medium(theme::BODY), None);
                match &page.machine {
                    Some(now) => {
                        kit::text(ui, now.as_str(), theme::bold(theme::BODY), None);
                    }
                    None => {
                        kit::faint(ui, "No machine now");
                    }
                }
                kit::faint(
                    ui,
                    match picked {
                        Some(_) => "you picked it",
                        None => "murmur picked it",
                    },
                );
            });
        });
    });
    if let Some(index) = chosen.filter(|index| *index != current) {
        let to: Option<Label> = index.checked_sub(1).map(|index| fit[index].name.clone());
        let ask = PageAsk::Move { to };
        app.act(Action::Page(ask.clone()), Request::Page(ask));
    }
}

fn may(app: &mut App, ui: &mut Ui, page: &PageInfo, one: &PageMachine, blocked: Option<&str>) {
    let mut pressed = false;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let name = format!("{} may serve the page", one.name);
            pressed = kit::switch(ui, &name, !one.never, blocked);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, one.name.as_str(), theme::regular(theme::BODY), None);
                kit::faint(ui, about(page, one));
            });
        });
    });
    if pressed {
        let ask = PageAsk::Never {
            machine: one.name.clone(),
            never: !one.never,
        };
        app.act(Action::Page(ask.clone()), Request::Page(ask));
    }
}

/// For a browser whose bookmark names a machine that is off.
fn addresses(ui: &mut Ui, page: &PageInfo) {
    let machines = page.machines.iter();
    let all: Vec<_> = machines
        .filter_map(|one| Some((&one.name, one.url.as_ref()?)))
        .collect();
    if all.is_empty() {
        return;
    }
    let title = "Addresses of the page";
    kit::text(ui, title, theme::medium(theme::BODY), None);
    kit::note(
        ui,
        "Each leads to the machine that serves the page. If a browser shows only its own error, \
         that machine is off. Then open another address.",
    );
    for (machine, url) in all {
        kit::controls(ui, |ui| {
            let color = Palette::of(ui).soft;
            kit::icon_in(ui, icons::DESKTOP, theme::ICON_LIST, color);
            kit::right(ui, |ui| {
                ui.push_id(machine, |ui| {
                    let name = format!("Copy the address of {machine}");
                    let copy = Button::new("Copy").icon(icons::COPY).small().named(&name);
                    if ui.add(copy).clicked() {
                        ui.ctx().copy_text(url.clone());
                    }
                });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, machine.as_str(), theme::regular(theme::BODY), None);
                    kit::faint(ui, text::one_line(url, 200));
                });
            });
        });
    }
}
