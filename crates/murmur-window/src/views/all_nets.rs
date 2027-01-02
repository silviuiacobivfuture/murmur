//! The one list of nets in the settings: each of the Human's machines on each net, the nets
//! that murmur found, and how far a move of a room is.

use eframe::egui::Ui;
use murmur_core::Label;
use murmur_proto::{
    NEVER_ACTIVE, NetCondition, NetLine, NetList, NetMachine, NetsRoom, NewNet, RoomMove, SignedIn,
};

use crate::{
    app::App,
    icons,
    kit::{self, Button, Select, icon_button_if},
    overlays::{
        Overlay, failure_lines,
        net::{Edit, NetEdit},
        net_move::{MoveSheet, steps},
    },
    text,
    theme::{self, Tone},
};

/// What the Human pressed.
enum Press {
    Edit(Edit),
    Ignore(SignedIn),
    Move(String, Label),
    Back(Label),
}

pub fn show(app: &mut App, ui: &mut Ui) {
    app.look_at_nets(ui.ctx());
    let blocked = app.model.blocked().map(ToOwned::to_owned);
    let blocked = blocked.as_deref();
    let Some(list) = app.nets.list.clone() else {
        match app.nets.failure.clone() {
            Some(failure) => {
                failure_lines(ui, &failure);
                if ui.add(Button::new("Try again").blocked(blocked)).clicked() {
                    app.nets.is_stale();
                }
            }
            None => {
                kit::faint(ui, "Looking at your nets");
            }
        }
        return;
    };
    let mut press = None;
    all(ui, &list, blocked, &mut press);
    match press {
        Some(Press::Edit(edit)) => app.overlay = Some(Overlay::Net(NetEdit::new(edit))),
        Some(Press::Ignore(net)) => app.ignore_net(net),
        Some(Press::Move(room, net)) => app.move_to_net(room, net),
        Some(Press::Back(net)) => {
            app.overlay = Some(Overlay::NetMove(Box::new(MoveSheet::back(net))));
        }
        None => {}
    }
}

fn all(ui: &mut Ui, list: &NetList, blocked: Option<&str>, press: &mut Option<Press>) {
    if let Some(moving) = &list.moving {
        is_moving(ui, moving, blocked, press);
    }
    for new in &list.new {
        ui.push_id((&new.net.server, &new.net.tailnet), |ui| {
            offer(ui, new, blocked, press);
        });
    }
    if list.nets.is_empty() {
        kit::note(
            ui,
            "You have no net yet, so your rooms work on any network.",
        );
    }
    for net in &list.nets {
        ui.push_id(net.name.as_str(), |ui| one(ui, list, net, blocked, press));
    }
    if !list.without.is_empty() {
        let rooms = rooms(&list.without);
        kit::note(ui, format!("Rooms on none of these nets: {rooms}"));
    }
    for guest in &list.guest {
        let net = guest.net.as_ref().map_or("no net", Label::as_str);
        kit::note(ui, format!("You are a guest in {}, on {net}.", guest.room));
    }
    kit::note(
        ui,
        "The list counts for all your rooms and machines. Every change asks for your murmur \
         password. A machine uses one net at a time.",
    );
}

fn rooms(rooms: &[NetsRoom]) -> String {
    let names: Vec<_> = rooms
        .iter()
        .map(|room| match room.is_here {
            true => room.name.to_string(),
            false => format!("{} (not on this machine)", room.name),
        })
        .collect();
    names.join(", ")
}

fn is_moving(ui: &mut Ui, moving: &RoomMove, blocked: Option<&str>, press: &mut Option<Press>) {
    kit::text(ui, moving.title(), theme::medium(theme::BODY), None);
    steps(ui, moving);
    if let Some(net) = &moving.back {
        let word = format!("Take it back to {net}");
        let back = Button::new(&word).blocked(blocked);
        if ui.add(back).clicked() {
            *press = Some(Press::Back(net.clone()));
        }
    }
    ui.add_space(8.0);
}

fn offer(ui: &mut Ui, new: &NewNet, blocked: Option<&str>, press: &mut Option<Press>) {
    let name = text::one_line(&new.net.tailnet, 60);
    let machines: Vec<_> = new.machines.iter().map(Label::as_str).collect();
    let machines = machines.join(", ");
    let (title, about) = match new.is_ignored {
        true => (
            format!("You ignore the net {name}"),
            format!("Found on {machines}."),
        ),
        false => (format!("New net found on {machines}"), name.clone()),
    };
    let id = new.net.id();
    let unknown = id
        .is_none()
        .then_some("murmur does not know its server yet");
    super::fields::setting(ui, &title, &about, |ui| {
        let what = format!("Add the net {name}");
        let add = Button::new("Add").named(&what).small();
        if ui.add(add.blocked(blocked.or(unknown))).clicked()
            && let Some(net) = id
        {
            *press = Some(Press::Edit(Edit::Found(net)));
        }
        let what = format!("Ignore the net {name}");
        let ignore = Button::new("Ignore").named(&what).small().blocked(blocked);
        if !new.is_ignored && ui.add(ignore).clicked() {
            *press = Some(Press::Ignore(new.net.clone()));
        }
    });
    if unknown.is_some() && !new.is_ignored {
        kit::note(ui, NEVER_ACTIVE);
    }
}

fn one(
    ui: &mut Ui,
    list: &NetList,
    net: &NetLine,
    blocked: Option<&str>,
    press: &mut Option<Press>,
) {
    let name = &net.name;
    kit::text(ui, name.as_str(), theme::medium(theme::BODY), None);
    let server = text::one_line(&net.id.server, 60);
    kit::faint(
        ui,
        format!("{} on {server}", text::one_line(&net.id.tailnet, 60)),
    );
    kit::note(
        ui,
        match net.rooms.is_empty() {
            true => "No room is on it.".to_owned(),
            false => format!("Rooms: {}", rooms(&net.rooms)),
        },
    );
    for machine in &net.machines {
        ui.push_id(machine.name.as_str(), |ui| {
            on_net(ui, machine, name, blocked, press);
        });
    }
    ui.horizontal_wrapped(|ui| {
        let this = net.machines.iter().find(|one| one.is_this);
        if this.is_some_and(|this| this.state == NetCondition::SignedIn) {
            let what = format!("Switch this machine to {name}");
            let switch = Button::new("Switch this machine").named(&what);
            if ui.add(switch.blocked(blocked)).clicked() {
                *press = Some(Press::Edit(Edit::Use(name.clone())));
            }
        }
        let others = list.nets.iter().filter(|other| other.name != *name);
        let others = others.flat_map(|other| &other.rooms).chain(&list.without);
        let others: Vec<_> = others.filter(|room| room.is_here).collect();
        if !others.is_empty() {
            let about = format!("To {name}. First you see what happens.");
            let options: Vec<_> = others
                .iter()
                .map(|room| (room.name.to_string(), about.clone()))
                .collect();
            let select = Select {
                id: "move a room",
                name: &format!("Move a room to {name}"),
                word: "Move a room here",
                blocked,
            };
            let chosen = select.show(ui, &options, None);
            if let Some(room) = chosen.and_then(|place| others.get(place)) {
                *press = Some(Press::Move(room.id.clone(), name.clone()));
            }
        }
        let what = format!("Rename the net {name}");
        if icon_button_if(ui, icons::PENCIL_SIMPLE, &what, blocked).clicked() {
            *press = Some(Press::Edit(Edit::Rename(name.clone())));
        }
        let used = (!net.rooms.is_empty()).then_some("A room is on it. Move the room first");
        let what = format!("Remove the net {name}");
        if icon_button_if(ui, icons::TRASH, &what, blocked.or(used)).clicked() {
            *press = Some(Press::Edit(Edit::Remove(name.clone())));
        }
    });
    ui.add_space(12.0);
}

/// How a machine is on a net, in the words of all screens.
fn words(machine: &NetMachine) -> String {
    if machine.online {
        return machine.state.words().into();
    }
    let mut words = match machine.seen {
        Some(at) => format!("off, seen {}", text::when(at, text::now())),
        None => "off or unknown".into(),
    };
    if matches!(machine.state, NetCondition::Active | NetCondition::SignedIn) {
        words += ". It was signed in";
    }
    words
}

fn on_net(
    ui: &mut Ui,
    machine: &NetMachine,
    net: &Label,
    blocked: Option<&str>,
    press: &mut Option<Press>,
) {
    let (name, is_off) = (&machine.name, machine.is_off);
    ui.horizontal_wrapped(|ui| {
        let shown = match machine.is_this {
            true => format!("{name} (this machine)"),
            false => name.to_string(),
        };
        kit::text(ui, shown, theme::regular(theme::BODY), None);
        let (glyph, tone) = match (machine.online, machine.state) {
            (true, NetCondition::Active) => (icons::CHECK_CIRCLE, Tone::Good),
            (false, _) | (_, NetCondition::SignedIn) => (icons::DESKTOP, Tone::Plain),
            _ => (icons::DESKTOP, Tone::Warn),
        };
        kit::badge(ui, glyph, &words(machine), tone);
        let (word, what) = match is_off {
            true => ("Let it work here", format!("Let {name} work on {net}")),
            false => ("Take off", format!("Take {name} off {net}")),
        };
        let button = Button::new(word).named(&what).small().blocked(blocked);
        if ui.add(button).clicked() {
            *press = Some(Press::Edit(Edit::Allow {
                net: net.clone(),
                machine: name.clone(),
                allowed: is_off,
            }));
        }
    });
    if is_off {
        kit::note(ui, "You took it off this net.");
    }
    if let Some(about) = machine.state.about().filter(|_| machine.online) {
        kit::note(ui, about);
    }
}
