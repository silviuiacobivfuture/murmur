//! The editor for the texts of agents, at the widths of a phone and a computer.

use eframe::egui;

use super::{
    Shots, open,
    support::{State, data, look, people, stage::Stage, starts},
};

const AGENT: &str = "api-refactor@desk";

fn state(mut state: State, words: &[&str]) -> State {
    state.status.approvals.clear();
    for word in words {
        assert!(starts::play(word, &mut state.starting, &mut state.status));
    }
    state
}

fn agent(stage: &mut Stage, who: &str) {
    stage.about(who);
    stage.reach("Open the text for ");
    stage.settle();
}

pub fn all(shots: &Shots) {
    let wanted = std::env::var("SIZES").unwrap_or("360,390,430,1280".into());
    for width in wanted.split(',') {
        let size = match width {
            "360" => (360.0, 780.0),
            "390" => (390.0, 844.0),
            "430" => (430.0, 932.0),
            _ => (1280.0, 800.0),
        };
        for (theme, look) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            let new = |state: State| {
                let stage = open(Some(state), size);
                stage.window.ctx.set_theme(theme);
                stage
            };
            let name = |name: &str| format!("text-{name}-{width}-{look}");
            own(shots, new, name, size.0 < 900.0);
            theirs(shots, new, name);
        }
    }
}

fn own(
    shots: &Shots,
    new: impl Fn(State) -> Stage,
    name: impl Fn(&str) -> String,
    is_narrow: bool,
) {
    let mut stage = new(state(data::busy(), &[]));
    stage.setting("Agents");
    stage.reach("Open the text");
    stage.wait_for(" of 4000");
    shots.save(&mut stage, &name("global"));
    stage.reach("Text for all agents");
    stage.write(" Ask early.");
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        starts::play("text meanwhile", &mut state.starting, &mut state.status);
    });
    stage.click("Save");
    stage.wait_for("saved another text on laptop meanwhile");
    shots.save(&mut stage, &name("behind"));
    stage.click("Keep mine");
    stage.wait_for("Saved. ");
    shots.save(&mut stage, &name("saved"));

    let mut stage = new(state(data::busy(), &["text long"]));
    agent(&mut stage, AGENT);
    stage.wait_for(" of 4000");
    stage.click("What counts");
    stage.wait_for("For all agents");
    shots.save(&mut stage, &name("counts"));
    stage.click("Versions");
    shots.save(&mut stage, &name("versions"));
    stage.click_on("on laptop · 28 characters");
    shots.save(&mut stage, &name("old"));
    stage.click("Claude helps");
    shots.save(&mut stage, &name("claude"));
    stage.reach("What do you want the text to say?");
    stage.write("Answer in short sentences");
    stage.reach("Ask Claude");
    stage.wait_for("I made it shorter");
    look::wait_until_steady(&mut stage);
    shots.save(&mut stage, &name("proposed"));
    stage.reach("Use this text");
    shots.save(&mut stage, &name("used"));

    let mut stage = new(state(data::busy(), &["text no-claude", "text proposal"]));
    agent(&mut stage, AGENT);
    stage.wait_for("proposes a change");
    shots.save(&mut stage, &name("asked"));
    stage.click("Proposals 1");
    shots.save(&mut stage, &name("proposal"));
    stage.click("Claude helps");
    stage.reach("What do you want the text to say?");
    stage.write("Shorter");
    stage.reach("Ask Claude");
    stage.wait_for("can ask Claude now");
    shots.save(&mut stage, &name("no-claude"));
    if is_narrow {
        stage.click("Text");
    }
    stage.reach("More for ");
    shots.save(&mut stage, &name("menu"));
}

fn theirs(shots: &Shots, new: impl Fn(State) -> Stage, name: impl Fn(&str) -> String) {
    let who = "frontend@laptop";
    let mut stage = new(state(people::shared(), &["text shown"]));
    agent(&mut stage, who);
    stage.wait_for("decides about this agent");
    shots.save(&mut stage, &name("theirs"));
    let mut stage = new(state(people::shared(), &["text refused"]));
    agent(&mut stage, who);
    stage.wait_for("said no");
    shots.save(&mut stage, &name("answered"));
}
