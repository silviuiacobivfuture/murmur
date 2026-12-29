//! Rooms, teams and what waits for a yes, named and sized as the pictures of
//! the page, for a comparison with it.

use eframe::egui::{self, Key};

use super::{
    Shots, open,
    support::{State, managed, people, stage::Stage},
};

fn state(has_pin: bool) -> State {
    let mut state = people::shared();
    managed::managed(&mut state.status);
    state.status.pin_set = has_pin;
    state.pin = has_pin.then(|| "4711".into());
    for room in &mut state.status.rooms {
        room.pin_set = Some(room.is_shown && has_pin);
    }
    state
}

/// Goes to a part of a page.
fn part(stage: &mut Stage, name: &str) {
    stage.reach(name);
}

pub fn all(shots: &Shots) {
    for (width, height) in [(390.0, 844.0), (700.0, 800.0), (1280.0, 800.0)] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let stage = |state: State| {
                let stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("{name}-{width}-{look}"));
            };
            let mut one = stage(state(true));
            save(&mut one, "home");
            one.reach("Locked");
            one.write("4711");
            one.key(Key::Enter);
            one.reach("See what it does");
            save(&mut one, "change");
            one.key(Key::Escape);
            one.view("Agents");
            save(&mut one, "agents");
            one.view("Settings");
            save(&mut one, "settings");
            one.view("Rooms");
            save(&mut one, "rooms");
            one.reach("New room");
            save(&mut one, "create");
            one.key(Key::Escape);
            one.reach("Join a room");
            one.wait_for("workshop");
            save(&mut one, "join");
            one.key(Key::Escape);
            one.reach("Open home, yours");
            save(&mut one, "room");
            part(&mut one, "Password and PIN");
            save(&mut one, "room-safety");
            one.reach("Change the password");
            save(&mut one, "password");
            one.key(Key::Escape);
            part(&mut one, "Leave");
            one.reach("Leave this room");
            save(&mut one, "leave");
            one.key(Key::Escape);
            one.view("Teams");
            save(&mut one, "teams");
            one.reach("New team from build");
            save(&mut one, "new-team");
            one.key(Key::Escape);
            one.reach("Open @");
            save(&mut one, "team");
            one.reach("Edit Rules");
            save(&mut one, "team-edit");
            one.key(Key::Escape);
            part(&mut one, "Members");
            save(&mut one, "team-members");
            part(&mut one, "Approvals");
            one.reach("Approvals between members");
            choose(&mut one, "Auto");
            one.wait_for("From then on, without asking you:");
            save(&mut one, "propose");
            one.key(Key::Escape);
            one.view("Agents");
            one.reach("Rename reviewer");
            one.press(egui::Modifiers::COMMAND, Key::A);
            one.write("lead");
            save(&mut one, "rename");
            one.key(Key::Escape);
            one.ctrl(Key::N);
            one.write("reviewer@desk");
            one.key(Key::Enter);
            one.reach("More for ");
            save(&mut one, "talk");
            // Without a PIN it is offered to set one.
            let mut one = stage(state(false));
            one.reach("See what it does");
            save(&mut one, "change-no-pin");
            one.reach("Set a PIN");
            save(&mut one, "first-pin");
        }
    }
}

fn choose(stage: &mut Stage, name: &str) {
    super::choose(stage, name);
    stage.settle();
}
