//! Short ways to look at a stage and to press things on it.

use std::time::Duration;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{
    AroundAsk, BackupAsk, DefaultsAsk, DriveAsk, LoginAsk, PeopleAsk, PlaneAsk, Request, RoomAsk,
    RouteAsk, SoundAsk, SshAsk,
};

use super::{State, stage::Stage};

/// Tall enough for every card, since only what is visible can be clicked.
pub const SIZE: (f32, f32) = (1120.0, 2_000.0);

pub fn stage(state: State, view: Key) -> Stage {
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(view);
    stage
}

pub fn listed(state: State) -> Stage {
    stage(state, Key::Num1)
}

pub fn shows(stage: &Stage, texts: &[&str]) {
    for text in texts {
        assert!(
            stage.shows(text),
            "{text:?} is missing, only {:?}",
            stage.names("")
        );
    }
}

pub fn hides(stage: &Stage, texts: &[&str]) {
    for text in texts {
        assert!(!stage.shows(text), "{text:?} is there");
    }
}

pub fn enabled(stage: &Stage, label: &str) -> bool {
    let node = stage.window.get_by_role_and_label(Kind::Button, label);
    !node.accesskit_node().is_disabled()
}

/// What a screen asks by itself, to show it.
pub fn reads(request: &Request) -> bool {
    matches!(
        request,
        Request::Work(_)
            | Request::Machine(_)
            | Request::Log(_)
            | Request::Ssh(SshAsk::Look { .. })
            | Request::Storage
            | Request::Nets
            | Request::Sounds(SoundAsk::Show | SoundAsk::Here { .. })
            | Request::Preview { .. }
            | Request::Defaults(DefaultsAsk::Show)
            | Request::Room(RoomAsk::Templates)
            | Request::Route(RouteAsk::Show)
            | Request::Drive(
                DriveAsk::Look { .. }
                    | DriveAsk::Parts { .. }
                    | DriveAsk::Memory { .. }
                    | DriveAsk::Room
            )
            | Request::Plane(PlaneAsk::Accounts | PlaneAsk::Projects { .. })
            | Request::Login(LoginAsk::Rooms | LoginAsk::Nets | LoginAsk::NetPreview { .. })
            | Request::Backup(BackupAsk::Show)
            | Request::People(
                PeopleAsk::Talk { .. }
                    | PeopleAsk::Wishes
                    | PeopleAsk::Around(AroundAsk::Look | AroundAsk::Mine)
            )
    )
}

/// What was asked in one of the rooms, without opening pictures and such.
pub fn seen_in(stage: &Stage, id: &str) -> Vec<Request> {
    let daemon = stage.daemon.as_ref().unwrap();
    let mut state = daemon.state.lock().unwrap();
    let mut seen = state.at(&Some(id.into())).seen.clone();
    seen.retain(|request| !reads(request));
    seen
}

/// The last request that changes something.
pub fn last(stage: &Stage) -> Option<Request> {
    stage.seen().into_iter().rfind(|request| !reads(request))
}

pub fn choose(stage: &mut Stage, menu: &str, option: &str) {
    stage.click(menu);
    let option = stage
        .window
        .get_by_role_and_label(Kind::MenuItemRadio, option);
    option.click();
    stage.settle();
}

pub fn nth(stage: &mut Stage, label: &str, place: usize) {
    let mut all = stage.window.get_all_by_label(label);
    all.nth(place).unwrap().click();
    drop(all);
    stage.settle();
}

/// Right after something vanished, the window takes no click. On a slow computer that
/// happens late, and then the time begins again.
pub fn wait_until_steady(stage: &mut Stage) {
    for _ in 0..10 {
        let before = stage.names("");
        std::thread::sleep(Duration::from_millis(650));
        stage.settle();
        if stage.names("") == before {
            return;
        }
    }
}
