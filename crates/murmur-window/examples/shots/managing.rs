//! Rooms and what waits for a yes, named and sized as the pictures of
//! the page, for a comparison with it.

use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable;

use super::{
    Shots, open,
    support::{State, board, managed, people, settings, stage::Stage},
};

fn state(has_pin: bool) -> State {
    let mut state = people::shared();
    assert!(board::play("tasks", &mut state.status));
    managed::managed(&mut state.status);
    settings::own_only(&mut state.status);
    // One of them came after the choice, and nobody leads.
    state.status.settings.agents[1].counts = false;
    state.status.settings.lacks = vec![murmur_proto::Lack::Lead];
    state.defaults.password = Some("a long password".into());
    state.status.pin_set = has_pin;
    state.pin = has_pin.then(|| "4711".into());
    for room in &mut state.status.rooms {
        room.pin_set = Some(room.is_shown && has_pin);
    }
    state
}

/// The change is the first that waits, so that it is drawn.
fn only_change(has_pin: bool) -> State {
    let mut state = state(has_pin);
    state.status.tasks.clear();
    state.status.approvals.clear();
    state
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
            let mut one = stage(only_change(true));
            unlock(&mut one);
            one.reach("See what it does");
            save(&mut one, "change");
            let mut one = stage(state(true));
            unlock(&mut one);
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
            // "Agents" is a view as well, so it is not pressed.
            let first = one.window.get_all_by_label_contains("SHOP · Shop").next();
            first.unwrap().scroll_to_me();
            save(&mut one, "room-agents");
            for (title, name) in [
                ("Overview", "overview"),
                ("Tasks and projects", "tasks"),
                ("People and machines", "people"),
                ("What it is for", "about"),
                ("New leads", "leads"),
                ("Name and leaving", "name"),
            ] {
                one.reach(title);
                save(&mut one, &format!("room-{name}"));
            }
            one.reach("Leave this room");
            save(&mut one, "leave");
            one.key(Key::Escape);
            one.act("Change the password, or log out", "Change the password");
            save(&mut one, "password");
            one.key(Key::Escape);
            one.reach("What it is for");
            one.reach("Edit Purpose");
            save(&mut one, "room-edit");
            one.key(Key::Escape);
            one.reach("Approvals between the agents");
            choose(&mut one, "Auto");
            one.wait_for("From then on, without asking you:");
            save(&mut one, "propose");
            one.key(Key::Escape);
            one.open_work("reviewer@desk");
            one.click("About");
            one.wait_for("Who reaches it");
            save(&mut one, "agent-about");
            one.view("Settings");
            one.reach("Change the default password");
            save(&mut one, "default");
            one.key(Key::Escape);
            one.open_work("reviewer@desk");
            one.act("More for reviewer@desk", "Rename");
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
            let mut one = stage(only_change(false));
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

fn unlock(stage: &mut Stage) {
    stage.key(Key::L);
    stage.write("4711");
    stage.key(Key::Enter);
}
