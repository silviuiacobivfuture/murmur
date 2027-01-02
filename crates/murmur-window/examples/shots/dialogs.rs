//! Dialogs, menus and long lists, named as the pictures of the page.

use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable;
use murmur_proto::AgentInfo;

use super::{
    Shots, open,
    support::{State, data, people, stage::Stage},
};

/// More agents than fit on a screen.
fn many() -> State {
    let mut state = data::busy();
    for machine in &mut state.status.machines {
        let model = machine.agents[0].clone();
        machine.agents.extend((0..32).map(|n| AgentInfo {
            name: format!("agent-{n}").parse().unwrap(),
            title: format!("Task number {n}"),
            ..model.clone()
        }));
    }
    state
}

fn press(stage: &mut Stage, label: &str) {
    let mut all = stage.window.get_all_by_label(label);
    all.next().unwrap().scroll_to_me();
    drop(all);
    stage.settle();
    stage.click(label);
}

pub fn all(shots: &Shots) {
    let dark = (egui::Theme::Dark, "dark");
    let light = (egui::Theme::Light, "light");
    for (size, (theme, look)) in [
        ((390.0, 844.0), dark),
        ((1280.0, 800.0), dark),
        ((1280.0, 800.0), light),
    ] {
        let save = |stage: &mut Stage, name: &str| {
            shots.save(stage, &format!("{name}-{}-{look}", size.0));
        };
        let new = |state| {
            let stage = open(Some(state), size);
            stage.window.ctx.set_theme(theme);
            stage
        };
        let mut stage = new(data::busy());
        stage.key(Key::F1);
        save(&mut stage, "dialog-help");
        stage.key(Key::Escape);
        stage.ctrl(Key::K);
        stage.write("re");
        save(&mut stage, "dialog-finder");
        stage.key(Key::Escape);
        stage.about("docs@desk");
        press(&mut stage, "Receive policy for docs@desk: Inbox");
        save(&mut stage, "dialog-menu");
        stage.key(Key::Escape);
        for (view, button, name) in [
            ("desk", "More for desk", "dialog-rename"),
            ("laptop", "More for laptop", "dialog-confirm"),
            ("room", "Set a PIN", "dialog-pin"),
            ("room", "Invite somebody", "dialog-invite"),
            ("Settings", "Open the page on a phone", "dialog-on-phone"),
        ] {
            match view {
                // Its parts stay open for the second dialog.
                "room" if name == "dialog-pin" => stage.room("home"),
                "room" => {}
                "desk" | "laptop" => stage.machine(view),
                view => stage.view(view),
            }
            press(&mut stage, button);
            match name {
                "dialog-rename" => stage.reach("Rename"),
                "dialog-confirm" => stage.reach("Remove from the room"),
                _ => {}
            }
            save(&mut stage, name);
            stage.key(Key::Escape);
        }

        let mut state = data::busy();
        state.pin = Some("1234".into());
        state.status.pin_set = true;
        let mut stage = new(state);
        stage.machine("laptop");
        stage.act("More for laptop", "Allow other machines here");
        stage.write("1234");
        stage.key(Key::Enter);
        stage.wait_for("Another machine wants it");
        save(&mut stage, "dialog-permit");

        let mut stage = new(data::busy());
        stage.ctrl(Key::K);
        stage.write("@web");
        stage.key(Key::Enter);
        stage.key(Key::Escape);
        save(&mut stage, "with-group");
        stage.key(Key::K);
        save(&mut stage, "marked-message");
        let mut stage = new(data::busy());
        std::thread::sleep(std::time::Duration::from_millis(700));
        stage.key(Key::J);
        save(&mut stage, "marked-card");
        let mut stage = new(many());
        stage.view("Agents");
        save(&mut stage, "many-agents");
        let mut stage = new(people::shared());
        stage.view("Agents");
        save(&mut stage, "shared");
    }
}
