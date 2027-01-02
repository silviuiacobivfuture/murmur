//! Home and the navigation, named and sized as the pictures of the page, for a
//! comparison with it.

use eframe::egui::{self, Key};
use murmur_proto::{Leading, Role};

use super::{
    LARGE, SMALL, Shots, open,
    support::{State, cards, data, inbox, people, stage::Stage},
};

/// What waits in both rooms, with new answers.
fn full() -> State {
    let mut state = people::shared();
    state.status.dialogs = vec![cards::question()];
    let answer = "The changelog is ready. Two entries still need a decision: whether the new \
                  limit counts as a fix, and who gets the credit for the Windows build.";
    state
        .history
        .insert(0, inbox::answer(301, "reviewer", 14, answer));
    let office = &mut state.elsewhere[0].1;
    let question = "Should the report round the numbers?";
    office.status.questions = vec![inbox::question(303, "reports", question)];
    office.status.roles.leading = Leading::Away {
        missing: None,
        agent: "frontend@laptop".parse().unwrap(),
        since: data::now() - 5 * data::MINUTE,
        restartable: false,
        failure: None,
    };
    let done = "November is done: 41 pages, all numbers checked.";
    office
        .history
        .insert(0, inbox::answer(302, "reports", 4, done));
    state.status.rooms[1].waiting = 3;
    state.status.rooms[0].waiting = 3;
    state
}

fn nothing() -> State {
    let mut state = people::shared();
    state.status.approvals.clear();
    state.elsewhere[0].1.status.approvals.clear();
    for room in &mut state.status.rooms {
        room.waiting = 0;
    }
    state
}

/// Goes to two agents first, so that there is something to continue with.
fn visit(stage: &mut Stage) {
    for who in ["frontend@laptop", "@web"] {
        stage.ctrl(Key::N);
        stage.write(who);
        stage.key(Key::Enter);
    }
    stage.write("The freeze moves to");
}

pub fn all(shots: &Shots) {
    for (width, height) in [(390.0, 844.0), (700.0, 900.0), (1280.0, 800.0)] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let stage = |state: State, height: f32| {
                let stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("{name}-{width}-{look}"));
            };
            let mut one = stage(full(), height);
            save(&mut one, "home");
            visit(&mut one);
            save(&mut one, "conversation");
            for (name, view) in [
                ("home-again", "Inbox"),
                ("agents", "Agents"),
                ("clipboard", "Clipboard"),
                ("settings", "Settings"),
            ] {
                one.view(view);
                save(&mut one, name);
            }
            one.ctrl(Key::Num4);
            save(&mut one, "messages");
            one.open_work("api-refactor@desk");
            save(&mut one, "work");
            let mut one = stage(full(), 3_000.0);
            visit(&mut one);
            one.view("Inbox");
            save(&mut one, "home-long");
            save(&mut stage(nothing(), height), "none");
            let mut state = nothing();
            state.status.role_requests = vec![cards::takeover(Role::Main)];
            save(&mut stage(state, height), "takeover");
        }
    }
}

/// Before any agent has joined.
pub fn joining(shots: &Shots) {
    for (size, name) in [(LARGE, "joining"), (SMALL, "joining-small")] {
        let mut stage = open(Some(data::empty()), size);
        shots.save(&mut stage, &format!("{name}-overview"));
        stage.ctrl(Key::Num4);
        shots.save(&mut stage, &format!("{name}-conversations"));
        stage.ctrl(Key::N);
        stage.write("@desk");
        shots.save(&mut stage, &format!("{name}-machine"));
    }
}
