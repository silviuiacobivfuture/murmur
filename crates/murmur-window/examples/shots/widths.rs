//! The same views at the widths of a phone, a tablet and a computer, for a
//! comparison with the page.

use eframe::egui::{self, Key};
use murmur_proto::{Event, Question, Reason};

use super::{
    LARGE, Shots, open,
    support::{State, data},
};

/// Reasons, a question with offered answers, and the orchestrator.
fn state() -> State {
    let mut state = data::busy();
    state.status.orchestrator = Some("api-refactor@desk".parse().unwrap());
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
    stage.ctrl(Key::Num5);
    shots.save(&mut stage, "steering-settings");
    stage.ctrl(Key::Num3);
    shots.save(&mut stage, "steering-conversations");
}

pub fn all(shots: &Shots) {
    let views = [
        ("Agents", "agents"),
        ("Messages", "messages"),
        ("Clipboard", "clipboard"),
        ("Transfers", "transfers"),
        ("Teams", "teams"),
        ("Home", "home"),
        ("Settings", "settings"),
    ];
    for (width, height) in [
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
            stage.ctrl(Key::Num5);
            shots.save(&mut stage, &format!("settings-low-{width}-{look}"));
        }
    }
}
