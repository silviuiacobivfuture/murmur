//! The notifications and sounds in the settings, and the search for a setting.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::Queryable;
use murmur_core::{Popups, Sound};
use murmur_proto::{NewsKind, Request, SoundAsk, SoundChange, SoundKind};
use support::{data, stage::Stage};

fn count(stage: &Stage, wanted: impl Fn(&Request) -> bool) -> usize {
    let seen = stage.seen();
    seen.iter().filter(|request| wanted(request)).count()
}

#[test]
fn notifications_are_chosen_in_the_settings() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 5000.0));
    stage.setting("Notifications");
    assert!(stage.shows(Popups::Simple.about()));
    stage.click("With buttons");
    let is_set = |request: &Request| matches!(request, Request::SetPopups { popups } if *popups == Popups::Buttons);
    assert_eq!(count(&stage, is_set), 1);
}

fn sound(stage: &Stage, wanted: &SoundAsk) -> usize {
    count(stage, |request| *request == Request::Sounds(wanted.clone()))
}

#[test]
fn sounds_are_set_for_all_machines_and_the_volume_for_one() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 5000.0));
    stage.setting("Notifications");
    stage.wait_for("The next sound plays on");
    let set = |change| SoundAsk::Set { change };
    stage.click_on("An agent ended its turn: No sound");
    stage.click("Done");
    let done = set(SoundChange::Type {
        news: NewsKind::TurnEnded,
        sound: Some(Sound::Done),
    });
    assert_eq!(sound(&stage, &done), 1);
    stage.wait_for("An agent ended its turn: Done");
    stage.click_on("Volume on desk: Medium");
    stage.click("Low");
    assert_eq!(sound(&stage, &SoundAsk::Volume { volume: 30 }), 1);
    stage.wait_for("Volume on desk: Low");
    stage.click("Play a sound on desk");
    assert_eq!(sound(&stage, &SoundAsk::Test { sound: None }), 1);
    stage.click("No sound while I look at murmur");
    let look = set(SoundChange::NotInFront { on: true });
    assert_eq!(sound(&stage, &look), 1);
}

#[test]
fn each_type_has_its_own_popup_and_a_group_has_one_for_all() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 5000.0));
    stage.setting("Notifications");
    stage.wait_for("A machine is too hot: pop-up");
    for news in NewsKind::ALL {
        assert!(stage.shows(news.title()), "{news}");
        let switch = format!("{}: pop-up", news.title());
        assert_eq!(stage.shows(&switch), news.has_popup(), "{news}");
    }
    let set = |change| SoundAsk::Set { change };
    stage.click("A machine is too hot: pop-up");
    let one = set(SoundChange::Popup {
        news: NewsKind::TooHot,
        on: false,
    });
    assert_eq!(sound(&stage, &one), 1);
    let kind = SoundKind::Machines;
    stage.click(&format!("{}: all pop-ups off", kind.title()));
    let all = set(SoundChange::Popups { kind, on: false });
    assert_eq!(sound(&stage, &all), 1);
}

#[test]
fn a_setting_is_found_by_its_name_and_opens_in_its_tab() {
    for size in [(1120.0, 740.0), (360.0, 740.0)] {
        let mut stage = Stage::new(Some(data::busy()), size);
        stage.view("Settings");
        stage.click("Find a setting");
        stage.write("zebra");
        assert!(stage.shows("No setting has these words. Try a shorter word."));
        stage.key(Key::Escape);
        stage.write("volume");
        stage.click("Volume, in Notifications");
        stage.wait_for("Machine that plays");
        let place = stage.window.get_by_role_and_label(Role::Heading, "Sounds");
        let top = place.rect().top();
        assert!(top > 0.0 && top < 400.0, "{size:?}: {top}");
    }
}

#[test]
fn the_palette_pauses_sounds_and_the_settings_end_it() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 5000.0));
    stage.ctrl(Key::K);
    stage.write("Pause sounds");
    stage.key(Key::Enter);
    let paused = |request: &Request| matches!(request, Request::Sounds(SoundAsk::Set { change: SoundChange::Pause { until } }) if *until > 0);
    assert_eq!(count(&stage, paused), 1);
    stage.setting("Notifications");
    stage.wait_for("Paused until");
    stage.click("End the pause");
    let ends = SoundChange::Pause { until: 0 };
    assert_eq!(sound(&stage, &SoundAsk::Set { change: ends }), 1);
    stage.wait_for("The next sound plays on");
}
