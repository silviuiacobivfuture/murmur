//! Ways that were long or hidden: each is one press now, from where the Human looks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use egui_kittest::kittest::Queryable;
use murmur_core::Policy;
use murmur_proto::{ApprovalOf, Change, ChangeAsk, Request};
use support::{
    data,
    look::{SIZE, hides, shows},
    stage::Stage,
};

const FREE: &str = "Let your agents talk to each other";

#[test]
fn agents_may_talk_freely_from_the_note_below_their_messages() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.click(FREE);
    let seen = stage.seen();
    // It is the same request as in the settings of the room, so the sheet with what
    // changes and the PIN come as there. Nothing changes before.
    let wanted = Change::Approval {
        of: ApprovalOf::Room,
        policy: Some(Policy::Auto),
    };
    let asks: Vec<_> = seen
        .iter()
        .filter_map(|request| match request {
            Request::Change(ask) => Some(ask),
            _ => None,
        })
        .collect();
    assert!(
        matches!(asks[0], ChangeAsk::Preview { change } if *change == wanted),
        "{asks:?}"
    );
}

#[test]
fn where_it_is_allowed_already_the_note_offers_nothing() {
    let mut state = data::busy();
    state.status.settings.approval = Some(Policy::Auto);
    let stage = Stage::new(Some(state), SIZE);
    hides(&stage, &[FREE]);
}

#[test]
fn the_page_is_turned_on_and_shown_in_one_step() {
    let mut state = data::busy();
    state.status.web = None;
    state.status.roles.page = None;
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(eframe::egui::Key::K);
    stage.write("on a phone");
    stage.key(eframe::egui::Key::Enter);
    shows(
        &stage,
        &["The web page is off.", "sign in with the password"],
    );
    stage.click("Turn on and show");
    stage.wait_for("Copy address");
    let on = Request::SetWeb { enabled: true };
    assert!(stage.seen().contains(&on));
}

#[test]
fn a_machine_that_is_too_old_says_what_to_do_and_copies_it() {
    let mut state = data::busy();
    let old = &mut state.status.machines[1];
    (old.facts, old.online) = (None, true);
    let name = old.name.clone();
    let mut stage = Stage::new(Some(state), (1120.0, 5_000.0));
    stage.view("Machines");
    stage.click_on(&format!("{name}, "));
    stage.wait_for(&format!("Run this command on {name} once."));
    stage.click("Copy murmur update");
    stage.wait_for("Copied");
}

#[test]
fn the_search_of_the_settings_finds_what_is_on_other_pages() {
    for (typed, title, there) in [
        ("kitty", "Program for new agents", "Receive policy"),
        ("old messages", "History and files", "Storage"),
    ] {
        let mut stage = Stage::new(Some(data::busy()), (1120.0, 5_000.0));
        stage.view("Settings");
        stage.reach("Find a setting");
        stage.write(typed);
        stage.click_on(title);
        stage.reach(&format!("Open: {title}"));
        stage.wait_for(there);
        assert!(stage.window.query_by_label("Find a setting").is_none());
    }
}
