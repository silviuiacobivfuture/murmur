//! The Inbox: all groups, the questions of Claude one after the other, one card at a
//! time on a small window, what was answered, and the map in Rooms.

use eframe::egui::{self, Key};
use murmur_proto::{Closed, Role};

use super::{
    Shots, open,
    support::{State, board, cards, data, inbox, people, stage::Stage},
};

const SIZES: [(f32, f32); 2] = [(390.0, 844.0), (1280.0, 860.0)];

/// Something in each group, and in both rooms.
fn full() -> State {
    let mut state = people::shared();
    assert!(board::play("tasks", &mut state.status));
    state.status.dialogs = vec![
        cards::questions(),
        cards::permission(9, "cargo test --workspace", false),
    ];
    state.status.role_requests = vec![cards::takeover(Role::Main)];
    let answer = "The changelog is ready. Two entries still need a decision.";
    state
        .history
        .insert(0, inbox::answer(301, "reviewer", 14, answer));
    let office = &mut state.elsewhere[0].1;
    let question = "Should the report round the numbers?";
    office.status.questions = vec![inbox::question(303, "reports", question)];
    state
}

fn nothing() -> State {
    let mut state = cards::quiet();
    state.status.machines.retain(|machine| machine.online);
    state.status.settings.lacks.clear();
    state
}

fn answer_all(stage: &mut Stage) {
    stage.reach("PostgreSQL");
    stage.reach("Next question");
    stage.reach("With a password");
    stage.reach("With a link by e-mail");
    stage.reach("Next question");
    stage.reach("Another answer");
    stage.write("Ask Ann, then decide");
    stage.key(Key::Enter);
}

pub fn all(shots: &Shots) {
    for (width, height) in SIZES {
        for (theme, look) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            let stage = |state: State, height: f32| {
                let stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("{width}-{look}-{name}"));
            };
            let mut one = stage(full(), height);
            save(&mut one, "1-inbox");
            if width < 600.0 {
                for place in 2..=6 {
                    one.click("Next");
                    save(&mut one, &format!("1-inbox-{place}"));
                }
            } else {
                save(&mut stage(full(), 3_400.0), "1-inbox-long");
                one.click_on("Permissions ");
                save(&mut one, "1-inbox-permissions");
            }
            let mut one = stage(cards::with(vec![cards::questions()]), height);
            one.reach("PostgreSQL");
            save(&mut one, "2-first");
            one.reach("Next question");
            one.reach("With a password");
            save(&mut one, "2-several");
            let mut one = stage(cards::with(vec![cards::questions()]), height);
            answer_all(&mut one);
            one.reach("Your answer: What");
            one.write("Finch");
            save(&mut one, "2-last");
            save(&mut stage(nothing(), height), "3-nothing");
            let mut one = stage(
                cards::with(vec![
                    cards::question(),
                    cards::permission(9, "ls", false),
                    cards::questions(),
                ]),
                height,
            );
            one.reach("Green");
            one.reach("Send answer");
            one.daemon.as_ref().unwrap().change(|state| {
                cards::close(state, Closed::Terminal);
            });
            one.wait_for("Nothing waits for you");
            save(&mut one, "4-answered");
            let mut one = stage(people::shared(), height);
            one.view("Rooms");
            save(&mut one, "5-rooms");
            let mut one = stage(data::busy(), 2_400.0);
            one.view("Rooms");
            save(&mut one, "5-rooms-long");
        }
    }
}
