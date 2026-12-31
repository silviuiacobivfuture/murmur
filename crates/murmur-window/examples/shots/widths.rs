//! The same views at the widths of a phone, a tablet and a computer, for a
//! comparison with the page.

use eframe::egui::{self, Key};
use murmur_proto::{Event, Question, Reason};

use super::{
    LARGE, Shots, open,
    support::{State, data},
};

/// Reasons, a question with offered answers, and the lead.
pub fn state() -> State {
    let mut state = data::busy();
    state.status.lead = Some("api-refactor@desk".parse().unwrap());
    state.status.approvals[0].reason = Some(Reason {
        why: "The login test fails since its change to the token format".into(),
        next: "I merge the branch once it confirms".into(),
        ..Reason::default()
    });
    let question = Question {
        from: "design-tokens".parse().unwrap(),
        text: "Which blue is the brand colour?".into(),
        why: "The buttons and links depend on it, and the guide lists two".into(),
        options: vec![
            "#1D4ED8, the dark one".into(),
            "#3B82F6, the light one".into(),
        ],
    };
    let author = state.status.machines[1].id;
    let question = data::item(author, "laptop", 950, 60_000, Event::Question(question));
    state.status.questions.push(question);
    state
}

pub fn steering(shots: &Shots) {
    let mut stage = open(Some(state()), LARGE);
    shots.save(&mut stage, "steering-overview");
    stage.ctrl(Key::Num1);
    shots.save(&mut stage, "steering-approvals");
    stage.ctrl(Key::Num8);
    shots.save(&mut stage, "steering-settings");
    stage.ctrl(Key::Num4);
    shots.save(&mut stage, "steering-conversations");
}

pub fn all(shots: &Shots) {
    let views = [
        ("Agents", "agents"),
        ("Messages", "messages"),
        ("Clipboard", "clipboard"),
        ("Transfers", "transfers"),
        ("Home", "home"),
        ("Tasks", "tasks"),
        ("Rooms", "rooms"),
        ("Machines", "machines"),
        ("Settings", "settings"),
    ];
    for (width, height) in [
        (360.0, 740.0),
        (430.0, 932.0),
        (390.0, 844.0),
        (700.0, 900.0),
        (1280.0, 800.0),
        (1920.0, 1080.0),
    ] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let mut stage = open(Some(state()), (width, height));
            stage.window.ctx.set_theme(theme);
            for (key, view) in views {
                stage.view(key);
                shots.save(&mut stage, &format!("{view}-{width}-{look}"));
            }
            // Tall enough for all of it.
            let mut stage = open(Some(state()), (width, 3_600.0));
            stage.window.ctx.set_theme(theme);
            stage.ctrl(Key::Num8);
            shots.save(&mut stage, &format!("settings-low-{width}-{look}"));
        }
    }
}

pub fn long_names(shots: &Shots) {
    let mut state = data::busy();
    let long = "a-very-long-agent-name-that-goes-on-and-on-until-the-limit-ends";
    let title = "A title that somebody made far too long, to see whether the layout still holds up";
    state.status.machines[1].name = format!("{}-x", "long-machine-name".repeat(3))
        .parse()
        .unwrap();
    for agent in &mut state.status.machines[1].agents {
        agent.title = title.into();
        agent.activity = "Doing many things at the same time. ".repeat(8);
    }
    state.status.machines[1].agents[0].name = long.parse().unwrap();
    let mut stage = open(Some(state), LARGE);
    shots.save(&mut stage, "42-long-names");
    stage.ctrl(Key::Num8);
    shots.save(&mut stage, "43-long-names-settings");
}
