#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::World;
use murmur_core::Sound;
use murmur_proto::{
    NewsKind, Reply, Request, SoundAsk, SoundChange, SoundKind, SoundReply, SoundSettings,
    SoundState,
};

fn reply(request: &Request) -> Reply {
    match request {
        Request::Sounds(SoundAsk::Show) => Reply::Sounds(SoundReply::State(Box::new(SoundState {
            settings: SoundSettings {
                hidden: [NewsKind::TooHot].into(),
                ..SoundSettings::default()
            },
            chosen: None,
            silence: None,
            plays: None,
            machines: Vec::new(),
            last: None,
        }))),
        _ => Reply::Done,
    }
}

#[tokio::test]
async fn every_type_is_shown_with_its_popup() {
    let mut world = World::new();
    assert_eq!(world.run(&["notifications"], reply).await, 0);
    let shown = world.out.text();
    for news in NewsKind::ALL {
        let line = shown.lines().find(|line| line.contains(news.title()));
        let line = line.unwrap_or_else(|| panic!("{news} is not in\n{shown}"));
        let words: Vec<_> = line.split_whitespace().collect();
        assert_eq!(words[0], news.as_str(), "{line}");
        let popup = match news {
            NewsKind::TooHot => "off",
            _ if news.has_popup() => "on",
            _ => "-",
        };
        assert!(words.contains(&popup), "{line}");
    }
}

#[tokio::test]
async fn one_type_or_a_whole_group_is_changed() {
    let news = NewsKind::TooHot;
    let kind = SoundKind::Machines;
    for (line, change) in [
        (
            &["notifications", "too_hot", "off"][..],
            SoundChange::Popup { news, on: false },
        ),
        (
            &["notifications", "machines", "on"],
            SoundChange::Popups { kind, on: true },
        ),
        (
            &["sounds", "set", "too_hot", "off"],
            SoundChange::Type { news, sound: None },
        ),
        (
            &["sounds", "set", "machines", "soft"],
            SoundChange::Kind {
                kind,
                sound: Some(Sound::Soft),
            },
        ),
    ] {
        let mut world = World::new();
        let code = world.run(line, reply).await;
        assert_eq!(code, 0, "{line:?}: {}", world.err.text());
        let asked = Request::Sounds(SoundAsk::Set { change });
        assert!(world.changes().contains(&asked), "{line:?}");
    }
}

#[tokio::test]
async fn what_cannot_be_set_says_why() {
    for (line, why) in [
        (
            &["notifications", "offline", "off"][..],
            "never shows a pop-up",
        ),
        (&["notifications", "done", "off"], "never shows a pop-up"),
        (&["sounds", "set", "paste", "soft"], "makes no sound"),
        (&["notifications", "too_hot"], "on|off"),
        (&["notifications", "zebra", "off"], "zebra"),
    ] {
        let mut world = World::new();
        assert_ne!(world.run(line, reply).await, 0, "{line:?}");
        let said = world.err.text();
        assert!(said.contains(why), "{line:?}: {said}");
        let set = |r: &Request| matches!(r, Request::Sounds(SoundAsk::Set { .. }));
        assert!(!world.changes().iter().any(set));
    }
}
