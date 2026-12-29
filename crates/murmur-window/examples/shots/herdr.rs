//! The layout herdr, dark and light, on a large window and on one like a phone.

use eframe::egui::{Key, Modifiers};

use super::{
    Shots,
    support::{
        cards,
        herdr::{LARGE, PHONE, open, state},
        stage::Stage,
    },
};

pub fn all(shots: &Shots) {
    for name in ["dark", "light"] {
        let mut stage = open(Some(state()), LARGE, name, |builder| builder.wgpu());
        shots.save(&mut stage, &format!("1280-1-{name}"));
        stage.after(Key::V);
        shots.save(&mut stage, &format!("1280-chooser-{name}"));
        stage.key(Key::Enter);
        shots.save(&mut stage, &format!("1280-2-{name}"));
    }
    keys(shots);
    dialogs(shots);
    phone(shots);
}

fn dark(size: (f32, f32)) -> Stage {
    open(Some(state()), size, "dark", |builder| builder.wgpu())
}

fn keys(shots: &Shots) {
    let mut stage = dark(LARGE);
    stage.after(Key::V);
    stage.click("API refactor, api-refactor@desk, working");
    stage.write("Please check the **error codes** first,\nthen `cargo test`.");
    shots.save(&mut stage, "typing");
    stage.after(Key::Minus);
    stage.click("docs, docs@desk, unknown");
    stage.after_with(Modifiers::SHIFT, Key::P);
    stage.write("the docs");
    shots.save(&mut stage, "rename");
    stage.key(Key::Enter);
    stage.after(Key::R);
    stage.key(Key::H);
    shots.save(&mut stage, "resize");
    stage.key(Key::Escape);
    stage.after(Key::X);
    shots.save(&mut stage, "closed");
    stage.after(Key::W);
    stage.key(Key::ArrowDown);
    shots.save(&mut stage, "navigate");
    stage.key(Key::Enter);
    shots.save(&mut stage, "office");
    stage.after(Key::B);
    shots.save(&mut stage, "slim");
}

fn dialogs(shots: &Shots) {
    let mut stage = dark(LARGE);
    stage.after(Key::V);
    stage.key(Key::Enter);
    for (key, modifiers, name) in [
        (Key::Questionmark, Modifiers::NONE, "keys"),
        (Key::G, Modifiers::NONE, "goto"),
        (Key::S, Modifiers::NONE, "settings"),
        (Key::D, Modifiers::SHIFT, "sure"),
        (Key::N, Modifiers::SHIFT, "new"),
    ] {
        stage.after_with(modifiers, key);
        shots.save(&mut stage, name);
        stage.key(Key::Escape);
    }
    stage.click("Menu of the pane Code reviewer on desk");
    shots.save(&mut stage, "menu");
    let mut state = cards::moving(vec![cards::takeover(murmur_proto::Role::Main)]);
    state.status.dialogs = vec![cards::question()];
    let mut stage = open(Some(state), LARGE, "dark", |builder| builder.wgpu());
    shots.save(&mut stage, "takeover");
}

fn phone(shots: &Shots) {
    for name in ["dark", "light"] {
        let mut stage = open(Some(state()), PHONE, name, |builder| builder.wgpu());
        stage.after(Key::V);
        stage.click("API refactor, api-refactor@desk, working");
        shots.save(&mut stage, &format!("390-2-{name}"));
        stage.click("Pane before");
        shots.save(&mut stage, &format!("390-1-{name}"));
        stage.click_on("Switch workspace, tab or agent");
        shots.save(&mut stage, &format!("390-drawer-{name}"));
    }
    let mut stage = dark(PHONE);
    stage.after(Key::Questionmark);
    shots.save(&mut stage, "390-keys");
    stage.key(Key::Escape);
    stage.after(Key::G);
    shots.save(&mut stage, "390-goto");
}
