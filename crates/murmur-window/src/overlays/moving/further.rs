//! The rooms to choose from. Those that this machine does not serve yet are there as well:
//! it gets into one as a part of the move, with the password, and while a machine of that
//! room is on.

use eframe::egui::Ui;
use murmur_core::Address;
use murmur_proto::{Failure, MachineInfo, RoomInfo, RoomState, RoomThere};

use super::{MoveSheet, Target, cancel_beside, choice, scroll};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Next, focus_once, room::What},
    people, text,
    theme::{self, Palette},
    views::all_rooms,
};

/// As the status writes the ID of a room.
pub fn id_of(room: &RoomThere) -> String {
    room.id.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What happens before the agent can move.
pub fn before(machine: &MachineInfo, room: &RoomInfo, state: &RoomState) -> String {
    let (on, to) = (&machine.name, &room.name);
    match state {
        RoomState::Waits { until } => format!(
            "No machine of {to} is on. {on} comes in by itself once one is, until {}. Move the \
             agent after that.",
            text::exact(*until)
        ),
        _ => format!("{on} does not serve {to} yet. With your password, murmur adds it first."),
    }
}

impl Target {
    fn further(there: &RoomThere) -> Self {
        let on: Vec<_> = there.machines.iter().map(|name| name.as_str()).collect();
        Self {
            room: RoomInfo {
                id: id_of(there),
                name: there.name.clone(),
                owner: None,
                is_own: true,
                is_shown: false,
                has_page: false,
                has_plane: false,
                machines: there.machines.len(),
                online: 0,
                waiting: 0,
                agents: Vec::new(),
                pin_set: None,
                is_ready: None,
                brief: None,
                members: Vec::new(),
            },
            further: Some(there.state.clone()),
            on: on.join(", "),
        }
    }

    fn about(&self) -> String {
        match &self.further {
            None => all_rooms::machines(self.room.machines, self.room.online),
            Some(RoomState::Waits { .. }) => {
                "murmur brings this machine in once one of its machines is on".into()
            }
            Some(RoomState::Away) => format!("On {}, off now", self.on),
            Some(_) => format!("On {}", self.on),
        }
    }
}

impl MoveSheet {
    /// Those of the Human only. An invitation is answered under Rooms.
    pub fn learn_further(&mut self, rooms: Vec<RoomThere>) {
        self.further = Some(rooms.into_iter().filter(|room| room.is_own).collect());
    }

    pub fn missed_further(&mut self, failure: &Failure) {
        self.further = Some(Vec::new());
        self.missed = Some(failure.message.clone());
    }

    /// What came of it for the machine. Returns the agent if it can follow now.
    pub fn entered(&mut self, room: &str, rooms: Vec<RoomThere>) -> Option<Address> {
        let now = rooms.iter().find(|one| id_of(one) == room);
        let state = now.map(|one| one.state.clone());
        self.learn_further(rooms);
        match state {
            Some(RoomState::Here) => return self.who.clone(),
            Some(RoomState::Failed(failure)) => self.refused(failure),
            _ => self.waiting = false,
        }
        None
    }

    pub(super) fn targets(&self, app: &App) -> Vec<Target> {
        let known = app.rooms();
        let others = known.iter().filter(|room| !room.is_shown);
        let others = others.map(|room| Target {
            room: room.clone(),
            further: None,
            on: String::new(),
        });
        let further = self.further.iter().flatten();
        // One that it just got into is shown until the agent follows.
        let further = further.filter(|there| {
            let id = id_of(there);
            let is_new = there.state != RoomState::Here || self.room.as_ref() == Some(&id);
            is_new && !known.iter().any(|room| room.id == id)
        });
        others.chain(further.map(Target::further)).collect()
    }

    pub(super) fn choose_room(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        (who, machine): (&Address, &MachineInfo),
        targets: &[Target],
    ) -> Next {
        let title = format!("Move {} to which room?", app.model.title(who));
        if crate::overlays::title(ui, &title) {
            return Next::Close;
        }
        let mut chosen = None;
        scroll(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for target in targets {
                let room = &target.room;
                let why = target.why(machine);
                let mark = people::mark(room);
                let name = [Some(room.name.to_string()), mark.clone(), why.clone()];
                let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");
                let why = why.as_deref();
                let pressed = choice(ui, ("room", &room.id), &name, why, |ui| {
                    line(ui, target, mark.as_deref(), why);
                });
                if why.is_none() {
                    focus_once(&mut self.focused, &pressed);
                }
                if pressed.clicked() && why.is_none() {
                    chosen = Some(room.id.clone());
                }
            }
            match &self.further {
                None => drop(kit::note(ui, "Looking for your other rooms")),
                Some(_) if targets.is_empty() => {
                    kit::note(ui, "You have no other room yet.");
                }
                Some(_) => {}
            }
            if let Some(missed) = &self.missed {
                let words = format!(
                    "Rooms that only your other machines serve are missing here: {missed}."
                );
                kit::note(ui, words);
            }
        });
        if chosen.is_some() {
            self.choose(Some(who.clone()), chosen);
        }
        let mut is_new = false;
        let blocked = app.model.blocked();
        let next = cancel_beside(ui, |ui| {
            let new = Button::new("New room").icon(icons::PLUS);
            is_new = ui.add(new.blocked(blocked)).clicked();
        });
        if is_new {
            app.edit_room(What::Create);
            return Next::Close;
        }
        next
    }
}

fn line(ui: &mut Ui, target: &Target, mark: Option<&str>, why: Option<&str>) {
    let p = Palette::of(ui);
    let color = if mark.is_some() { p.guest } else { p.soft };
    kit::icon_in(ui, icons::STACK, theme::ICON_LIST, color);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(((ui.available_height() - 38.0) / 2.0).max(0.0));
        kit::line(ui, 20.0, |ui| {
            let name = target.room.name.as_str();
            kit::text(ui, name, theme::medium(theme::BODY), None);
            if let Some(mark) = mark {
                kit::text_in(ui, mark, theme::regular(theme::SMALL), p.guest);
            }
        });
        let about = why.map_or_else(|| target.about(), ToOwned::to_owned);
        kit::text_in(ui, about, theme::regular(theme::SMALL), p.soft);
    });
}
