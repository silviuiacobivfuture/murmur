//! Agents of one name on two machines, at the widths of the page's pictures.

use eframe::egui::{Key, Theme};

use super::{
    Shots, open,
    support::{herdr, twins::twins},
};

const SIZES: [(f32, f32); 3] = [(390.0, 844.0), (700.0, 900.0), (1280.0, 800.0)];

pub fn all(shots: &Shots) {
    for size in SIZES {
        for (look, theme) in [("dark", Theme::Dark), ("light", Theme::Light)] {
            let mut stage = open(Some(twins()), size);
            stage.window.ctx.set_theme(theme);
            let mut save = |stage: &mut _, name: &str| {
                shots.save(stage, &format!("twins-{name}-{}-{look}", size.0));
            };
            save(&mut stage, "home");
            stage.ctrl(Key::Num2);
            save(&mut stage, "agents");
            stage.ctrl(Key::Num3);
            save(&mut stage, "messages");
            for (name, who) in [("conversation", "reviewer@desk"), ("long", "shop@laptop")] {
                stage.ctrl(Key::N);
                if name == "long" {
                    save(&mut stage, "write");
                }
                stage.write(who);
                stage.key(Key::Enter);
                save(&mut stage, name);
            }
            stage.open_work("nightly@laptop");
            save(&mut stage, "work");
            stage.ctrl(Key::Num5);
            save(&mut stage, "settings");
            in_herdr(shots, size, look);
        }
    }
}

fn in_herdr(shots: &Shots, size: (f32, f32), look: &str) {
    let mut state = herdr::state();
    let twins = twins();
    state.status = twins.status;
    let mut stage = herdr::open(Some(state), size, look, |builder| builder.wgpu());
    let mut save = |stage: &mut _, name: &str| {
        shots.save(stage, &format!("twins-herdr-{name}-{}-{look}", size.0));
    };
    save(&mut stage, "one");
    if size.0 > 600.0 {
        stage.after(Key::V);
        save(&mut stage, "chooser");
        stage.click("nightly, nightly@laptop, working");
        save(&mut stage, "two");
    } else {
        stage.click_on("Switch workspace");
        save(&mut stage, "switch");
        return;
    }
    stage.after(Key::G);
    save(&mut stage, "goto");
}
