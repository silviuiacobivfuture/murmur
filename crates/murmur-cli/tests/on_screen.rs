//! What murmur shows on the screen, from the command line.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::World;
use murmur_proto::{
    BoxStyle, LocalAsk, LocalPlace, LocalReply, LocalScreen, OnMonitor, Reply, Request,
    ScreenChange, ScreenPart, ScreenPlace, ScreenSettings, Spot,
};

fn reply(request: &Request) -> Reply {
    let mut settings = ScreenSettings::default();
    settings.files.edge = 60;
    let place = LocalPlace {
        cursor: "all".into(),
        terminal: None,
        keys: None,
        at_login: None,
        screen: Some(LocalScreen {
            settings,
            problem: None,
        }),
    };
    match request {
        Request::Local(LocalAsk::Look) => Reply::Local(LocalReply {
            place: Some(place),
            ..LocalReply::default()
        }),
        Request::Local(_) => Reply::Local(LocalReply::default()),
        Request::Sounds(murmur_proto::SoundAsk::Show) => Reply::Sounds(
            murmur_proto::SoundReply::State(Box::new(murmur_proto::SoundState {
                settings: murmur_proto::SoundSettings::default(),
                chosen: None,
                silence: None,
                plays: None,
                machines: Vec::new(),
                last: None,
            })),
        ),
        _ => Reply::Done,
    }
}

#[tokio::test]
async fn each_setting_has_a_command() {
    let place = |spot, monitor, edge| ScreenPlace {
        spot,
        monitor,
        edge,
    };
    let files = ScreenPart::Progress;
    let boxes = ScreenPart::Boxes;
    for (line, change) in [
        (
            &["style", "murmur"][..],
            ScreenChange::Style {
                style: BoxStyle::Murmur,
            },
        ),
        (&["progress", "off"], ScreenChange::Progress { on: false }),
        (
            // The distance that nobody named stays.
            &["place", "progress", "left"],
            ScreenChange::Place {
                part: files,
                place: place(Spot::Left, OnMonitor::Pointer, 60),
            },
        ),
        (
            &["place", "boxes", "top", "--edge", "8", "--screen", "main"],
            ScreenChange::Place {
                part: boxes,
                place: place(Spot::Top, OnMonitor::Main, 8),
            },
        ),
        (&["reset"], ScreenChange::Reset),
    ] {
        let mut world = World::new();
        let line: Vec<_> = ["notifications"].iter().chain(line).copied().collect();
        let code = world.run(&line, reply).await;
        assert_eq!(code, 0, "{line:?}: {}", world.err.text());
        let asked = Request::Local(LocalAsk::Screen { change });
        assert!(world.requests.lock().unwrap().contains(&asked), "{line:?}");
    }
}

#[tokio::test]
async fn the_test_shows_a_sample_and_changes_nothing() {
    let mut world = World::new();
    assert_eq!(world.run(&["notifications", "test"], reply).await, 0);
    let asked = world.requests.lock().unwrap().clone();
    assert!(asked.contains(&Request::Local(LocalAsk::TryScreen)));
    let changes = |one: &Request| matches!(one, Request::Local(LocalAsk::Screen { .. }));
    assert!(!asked.iter().any(changes));
}

#[tokio::test]
async fn a_wrong_word_or_distance_is_refused_before_anything_is_asked() {
    for line in [
        &["notifications", "place", "boxes", "outside"][..],
        &["notifications", "place", "boxes", "top", "--edge", "60000"],
        &["notifications", "style", "pink"],
    ] {
        let mut world = World::new();
        assert_ne!(world.run(line, reply).await, 0, "{line:?}");
        assert!(world.requests.lock().unwrap().is_empty(), "{line:?}");
    }
}

#[tokio::test]
async fn the_list_of_types_says_where_they_are_shown() {
    let mut world = World::new();
    world.run(&["notifications"], reply).await;
    let shown = world.out.text();
    assert!(shown.contains("progress place"), "{shown}");
    assert!(shown.contains("bottom-right, 60 points"), "{shown}");
}
