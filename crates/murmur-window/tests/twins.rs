//! Agents of one name on two machines: wherever one of them is named, the
//! window says on which machine it is, and that is never cut first.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use support::{data, herdr, look::shows, stage::Stage, twins::twins};

const WIDE: (f32, f32) = (1280.0, 800.0);
const PHONE: (f32, f32) = (390.0, 844.0);

/// How wide something is drawn, and where.
fn places(stage: &Stage, label: &str) -> Vec<eframe::egui::Rect> {
    let found = stage.window.query_all_by_label(label);
    found
        .map(|node| {
            let place = node.accesskit_node().raw_bounds().unwrap();
            eframe::egui::Rect::from_min_max(
                eframe::egui::pos2(place.x0 as f32, place.y0 as f32),
                eframe::egui::pos2(place.x1 as f32, place.y1 as f32),
            )
        })
        .collect()
}

#[test]
fn every_view_says_on_which_machine_an_agent_is() {
    for size in [PHONE, WIDE] {
        let mut stage = Stage::new(Some(twins()), size);
        // The Inbox: a question, a request, an answer and who is at work. A small window
        // shows one card at a time.
        for who in ["reviewer@laptop", "nightly@build-box", "nightly@laptop"] {
            while size == PHONE && !stage.shows(who) {
                stage.click("Next");
            }
            shows(&stage, &[who]);
        }
        stage.open_work("nightly@laptop");
        shows(&stage, &["Write to nightly@laptop"]);
        stage.open_work("shop@laptop");
        shows(&stage, &["… on laptop"]);
        stage.view("Rooms");
        stage.reach("Open home, yours");
        stage.reach("Agents");
        shows(&stage, &["reviewer@desk", "reviewer@laptop"]);
        stage.ctrl(Key::N);
        shows(&stage, &["nightly@build-box", "nightly@laptop"]);
        stage.key(Key::Escape);
    }
}

#[test]
fn a_long_title_never_pushes_the_machine_out() {
    for size in [PHONE, WIDE] {
        let mut stage = Stage::new(Some(twins()), size);
        stage.open_work("shop@laptop");
        let all = places(&stage, "laptop");
        assert!(!all.is_empty());
        let window = eframe::egui::Rect::from_min_size(Default::default(), size.into());
        for place in all {
            assert!(window.contains_rect(place), "{place:?} at {size:?}");
            assert!(place.width() > 50.0, "{place:?} is cut at {size:?}");
        }
    }
}

#[test]
fn the_window_says_which_machine_it_belongs_to() {
    let stage = Stage::new(Some(twins()), WIDE);
    shows(&stage, &["This is desk"]);
    let mut stage = Stage::new(Some(twins()), PHONE);
    stage.view("Machines");
    shows(&stage, &["this machine"]);
    let stage = herdr::opened(herdr::state());
    shows(&stage, &["This is desk"]);
}

#[test]
fn one_machine_alone_has_nothing_to_tell_apart() {
    let mut state = data::busy();
    state.status.machines.truncate(1);
    let mut stage = Stage::new(Some(state), WIDE);
    stage.open_work("reviewer@desk");
    shows(&stage, &["Write to Code reviewer"]);
    assert!(!stage.shows("Write to Code reviewer on"));
}

#[test]
fn panes_and_the_list_of_herdr_have_the_machine() {
    let mut state = herdr::state();
    state.status = twins().status;
    let mut stage = herdr::opened(state);
    stage.after(Key::V);
    stage.click("nightly, nightly@laptop, working");
    let panes = stage.names("Pane: ");
    assert!(
        panes.contains(&"nightly@laptop, has the focus".to_owned()),
        "{panes:?}"
    );
    shows(&stage, &["Menu of the pane nightly@laptop"]);
}
