//! What an agent did, at the widths of a phone and a computer.

use eframe::egui;

use super::{
    Shots, open,
    support::{State, data, stage::Stage, talks, work},
};

const AGENT: &str = "api-refactor@desk";

pub fn state() -> State {
    let mut state = data::busy();
    state.status.approvals.clear();
    state.work = work::sample();
    state.history = talks::talks();
    state
}

fn work_of(state: State, who: &str, size: (f32, f32), theme: egui::Theme) -> Stage {
    let mut stage = open(Some(state), size);
    stage.window.ctx.set_theme(theme);
    stage.open_work(who);
    stage.settle();
    stage
}

/// Scrolls up until this is well in view.
fn up_to(stage: &mut Stage, text: &str) {
    while !stage.shows(text) {
        stage.scroll(-100.0);
    }
    stage.scroll(-150.0);
}

pub fn all(shots: &Shots) {
    for size in [(390.0, 844.0), (1280.0, 800.0)] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let name = |name: &str| format!("{name}-{}-{look}", size.0);
            let new = |state| work_of(state, AGENT, size, theme);
            let mut stage = new(state());
            shots.save(&mut stage, &name("work"));
            up_to(&mut stage, "Read 4 files");
            shots.save(&mut stage, &name("middle"));
            stage.press_line("Read 4 files, ran 2 commands");
            shots.save(&mut stage, &name("work-open"));
            stage.scroll(200.0);
            stage.press_line("Ran cargo test --workspace");
            stage.scroll(200.0);
            shots.save(&mut stage, &name("output"));

            let mut stage = new(state());
            up_to(&mut stage, "Subagent Plan");
            stage.press_line("Subagent Explore, Find");
            stage.settle();
            shots.save(&mut stage, &name("subagent"));
            stage.press_line("Subagent Explore, Check");
            stage.settle();
            shots.save(&mut stage, &name("subagents"));

            let mut stage = new(state());
            up_to(&mut stage, "Subagent Plan");
            stage.press_line("Subagent Plan");
            shots.save(&mut stage, &name("subagent-missing"));

            let mut stage = new(state());
            up_to(&mut stage, "Ran a command");
            stage.press_line("Ran a command");
            shots.save(&mut stage, &name("secret"));
            stage.daemon.as_ref().unwrap().change(|state| {
                let said = work::said(murmur_proto::Actor::Agent, "", "Now the tests.");
                work::more(&mut state.work, vec![said.clone(), said]);
            });
            stage.wait_for("2 new below");
            shots.save(&mut stage, &name("new-below"));

            let mut stage = new(state());
            stage.click("With others");
            shots.save(&mut stage, &name("with"));
            stage.scroll(-300.0);
            shots.save(&mut stage, &name("with-middle"));

            for code in ["pin_needed", "outdated", "missing", "away", "busy"] {
                let mut state = state();
                let code = format!("work.{code}");
                state.work.refuse = Some(work::refusal(&code, "it did not work"));
                let mut stage = work_of(state, "frontend@laptop", size, theme);
                shots.save(&mut stage, &name(&code));
            }
            let mut state = state();
            state.pin = Some("1234".into());
            state.status.pin_set = true;
            shots.save(&mut new(state), &name("locked"));
        }
    }
}
