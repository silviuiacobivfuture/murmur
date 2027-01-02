//! Whose something is: the same sign, name and person wherever it stands.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use support::{
    look::{hides, shows},
    stage::Stage,
    whose,
};

const WIDE: (f32, f32) = (1280.0, 1_500.0);
const NARROW: (f32, f32) = (360.0, 1_500.0);

fn chat(size: (f32, f32), name: &str) -> Stage {
    let mut stage = Stage::new(Some(whose::room()), size);
    stage.view("Chats");
    stage.reach(name);
    stage.settle();
    stage
}

#[test]
fn a_message_says_who_wrote_it_and_to_whom() {
    for size in [WIDE, NARROW] {
        let stage = chat(size, "Code reviewer, reviewer@desk");
        shows(&stage, &["bob, for you", "API refactor", "Code reviewer"]);
        // The plan went to an agent of bob, whose answer has his name beside it.
        shows(&stage, &["Frontend: settings page", "bob"]);
        // The Human's own words need no name.
        let own = stage.window.query_all_by_label("You").count();
        assert_eq!(own, 0, "{size:?}");
    }
}

#[test]
fn a_line_of_the_list_says_whose_an_agent_is() {
    let mut stage = Stage::new(Some(whose::room()), WIDE);
    stage.view("Chats");
    shows(&stage, &["frontend@laptop, of bob"]);
    hides(&stage, &["reviewer@desk, of"]);
}

#[test]
fn the_field_says_whose_message_is_answered() {
    let mut stage = chat(WIDE, "Code reviewer, reviewer@desk");
    stage.key(Key::Escape);
    stage.key(Key::R);
    shows(&stage, &["Reply to", "Good. Then merge it."]);
    // An agent of bob is offered with his name.
    stage.write(" @front");
    shows(&stage, &["frontend@laptop of bob"]);
}

#[test]
fn the_help_explains_the_colours() {
    for size in [WIDE, NARROW] {
        let mut stage = Stage::new(Some(whose::room()), size);
        stage.key(Key::F1);
        shows(
            &stage,
            &[
                "What the colours mean",
                "The lead",
                "It always has the crown. The lead of another person has the sign of that \
                 person too.",
                "Your agents",
                "Agents of other people",
                "Your own messages are at the right.",
                "A shared room",
                "Green, amber and red only say how something is going.",
            ],
        );
    }
}
