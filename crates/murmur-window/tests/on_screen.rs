//! What murmur shows on the screen by itself, in the settings: who draws the boxes, where
//! they are, the card with the progress, and the test of both.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    BoxStyle, ControlAsk, LocalAsk, Request, ScreenChange, ScreenPart, ScreenPlace, ScreenSettings,
    Spot,
};
use support::{data, stage::Stage};

fn stage() -> Stage {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 5_000.0));
    stage.setting("Notifications");
    stage.wait_for("Who shows the boxes");
    stage
}

fn asked(stage: &Stage) -> Vec<LocalAsk> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Control(ControlAsk::Do { change, .. }) => match *change {
            Request::Local(ask) => Some(ask),
            _ => None,
        },
        _ => None,
    })
    .collect()
}

#[test]
fn a_press_in_the_picture_chooses_the_place() {
    let mut stage = stage();
    stage.reach("Notification boxes: Bottom left");
    let place = ScreenPlace {
        spot: Spot::BottomLeft,
        ..ScreenSettings::default().boxes
    };
    let part = ScreenPart::Boxes;
    let change = ScreenChange::Place { part, place };
    assert_eq!(asked(&stage), [LocalAsk::Screen { change }]);
}

#[test]
fn the_place_that_is_set_sends_nothing() {
    let mut stage = stage();
    stage.reach("Progress of files: Bottom right");
    assert!(asked(&stage).is_empty());
}

#[test]
fn the_style_and_the_sample_are_one_press_each() {
    let mut stage = stage();
    stage.click("murmur");
    let style = BoxStyle::Murmur;
    let change = ScreenChange::Style { style };
    assert_eq!(asked(&stage), [LocalAsk::Screen { change }]);
    stage.reach("Test the places");
    assert_eq!(asked(&stage).last(), Some(&LocalAsk::TryScreen));
}

#[test]
fn nine_places_for_each_part_have_a_name() {
    let stage = stage();
    for part in ["Notification boxes", "Progress of files"] {
        for spot in Spot::ALL {
            let name = format!("{part}: {}", spot.title());
            assert_eq!(stage.window.query_all_by_label(&name).count(), 1, "{name}");
        }
    }
}

#[test]
fn the_hotkeys_say_what_the_second_set_is_for() {
    let mut stage = stage();
    stage.setting("This machine");
    stage.wait_for("The second set is for a Moonlight stream.");
}

#[test]
fn hotkeys_are_changed_in_the_settings() {
    let mut stage = stage();
    stage.setting("This machine");
    stage.wait_for("The second set is for a Moonlight stream.");
    stage.reach("Change the hotkeys");
    stage.wait_for("An empty field keeps its key.");
    stage.ctrl(Key::A);
    stage.write("F7");
    stage.key(Key::Enter);
    let last = asked(&stage).pop();
    assert!(
        matches!(&last, Some(LocalAsk::InstallKeys { copy: Some(copy), .. }) if copy == "F7"),
        "{last:?}"
    );
}
