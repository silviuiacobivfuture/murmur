//! A lead that is away, and which machine serves the page.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    ClaudeThere, LeadAsk, LeadChange, LeadGone, LeadLack, Leading, PageAsk, Request, RoomAsk,
    Sender, Tools,
};
use support::{
    cards,
    look::{SIZE, hides, last, listed, shows},
    stage::Stage,
};

/// What no screen offers any more.
const CHOICES: [&str; 8] = [
    "Choose another agent",
    "Choose who leads",
    "Choose the lead",
    "Change the lead",
    "Start a new one",
    "Start a new lead",
    "Wait for it",
    "Nobody for now",
];

#[test]
fn a_room_without_a_lead_says_what_murmur_needs_and_offers_no_choice() {
    let mut state = cards::away(true, Some(cards::not_logged_in()));
    if let Leading::Away { missing, .. } = &mut state.status.roles.leading {
        *missing = Some(LeadLack::NoAgent.words());
    }
    let mut stage = listed(state);
    shows(
        &stage,
        &[
            "This room has no lead",
            "The last start did not work",
            "Claude Code is not logged in [start.not_logged_in]",
            "Open Machines",
        ],
    );
    hides(&stage, &CHOICES);
    hides(&stage, &["Start it again"]);
    stage.room("home");
    hides(&stage, &CHOICES);
}

#[test]
fn a_yes_that_is_missing_is_one_press() {
    let mut state = cards::away(false, None);
    cards::forbid(&mut state.status);
    state.status.roles.lead_asks = Some(LeadAsk::AllowStart);
    let mut stage = listed(state);
    stage.click("Allow starts on desk");
    let asked = Request::AllowStart { allowed: true };
    assert!(stage.seen().contains(&asked));
}

/// murmur looks after the lead, so nobody is asked while it does.
#[test]
fn while_murmur_helps_itself_nothing_waits() {
    let mut state = cards::away(true, None);
    state.status.roles.lead_asks = None;
    let mut stage = listed(state);
    shows(&stage, &["Nothing waits for you"]);
    hides(&stage, &["This room has no lead"]);
    stage.room("home");
    shows(&stage, &["murmur looks for another lead."]);
    hides(&stage, &CHOICES);
}

#[test]
fn if_no_machine_can_start_one_the_way_out_is_there() {
    let mut state = cards::away(false, None);
    for machine in &mut state.status.machines {
        machine.agents.clear();
        let facts = machine.facts.get_or_insert_default();
        facts.tools = Some(Tools {
            claude: ClaudeThere::NoPlugin,
            keys: None,
        });
    }
    let stage = listed(state);
    shows(
        &stage,
        &[
            "Claude Code on desk does not know murmur",
            "Copy murmur plugin install",
        ],
    );
    hides(&stage, &CHOICES);
}

/// The menu says why instead of a dialog that asks who leads next.
#[test]
fn the_lead_is_not_removed_and_not_moved() {
    let mut state = support::data::busy();
    state.status.lead = Some("api-refactor@desk".parse().unwrap());
    let mut stage = Stage::new(Some(state), SIZE);
    stage.about("api-refactor@desk");
    stage.click("More for api-refactor@desk");
    assert!(stage.describes("a room always has one"));
    for name in ["Remove from the room", "Move to another room"] {
        let all = stage.window.query_all_by_label_contains(name);
        for one in all {
            one.click();
        }
    }
    stage.settle();
    hides(&stage, &["Who leads next?", "Remove agent"]);
    let is_asked = |request: &Request| matches!(request, Request::DismissAgent { .. });
    assert!(!stage.seen().iter().any(is_asked));
}

#[test]
fn a_guest_reads_whose_room_it_is_and_can_do_nothing() {
    let mut state = support::people::shared();
    let office = &mut state.elsewhere[0].1.status;
    office.roles = cards::away(true, None).status.roles;
    office.approvals.clear();
    let mut stage = Stage::new(Some(state), SIZE);
    stage.click("Choose a room, 1 waiting in others");
    let option = stage
        .window
        .get_by_role_and_label(Kind::MenuItemRadio, "office");
    option.click();
    stage.wait_for("not yours");
    stage.ctrl(Key::Num1);
    shows(&stage, &["This room has no lead"]);
    hides(
        &stage,
        &["Open Machines", "Start it again", "Start a new one"],
    );
}

#[test]
fn the_page_moves_in_one_step_and_a_machine_can_be_left_out() {
    let mut stage = listed(cards::quiet());
    stage.setting("Access");
    shows(
        &stage,
        &[
            "Served by",
            "murmur picked it",
            "Serves the page now",
            "Can serve the page",
            "Offline",
            "Addresses of the page",
        ],
    );
    stage.pick("Machine that serves the page", "laptop");
    let to = Some("laptop".parse().unwrap());
    assert_eq!(last(&stage), Some(Request::Page(PageAsk::Move { to })));
    shows(
        &stage,
        &[
            "laptop gets the page. This takes some seconds",
            "you picked it",
        ],
    );
    stage.reach("build-box may serve the page");
    let machine = "build-box".parse().unwrap();
    let ask = PageAsk::Never {
        machine,
        never: true,
    };
    assert_eq!(last(&stage), Some(Request::Page(ask)));
    shows(&stage, &["You do not want the page there"]);
}

#[test]
fn it_is_said_why_no_machine_serves_the_page() {
    let mut state = cards::quiet();
    state.status.web = None;
    let page = state.status.roles.page.as_mut().unwrap();
    (page.machine, page.is_here) = (None, false);
    for one in &mut page.machines {
        one.online = false;
    }
    let mut stage = listed(state);
    stage.setting("Access");
    shows(
        &stage,
        &[
            "No machine now",
            "No machine that may serve the page is on.",
            "No machine serves it now",
        ],
    );
}

#[test]
fn what_is_missing_and_why_another_one_leads_is_said() {
    let mut state = cards::away(false, None);
    if let Leading::Away { missing, .. } = &mut state.status.roles.leading {
        *missing = Some(LeadLack::NoPin.words());
    }
    let stage = listed(state);
    shows(&stage, &["This room has no lead", "murmur pin set"]);

    let mut state = cards::quiet();
    let lead = "docs@desk".parse().unwrap();
    let before = "api@laptop".parse().unwrap();
    let change = LeadChange::new(5, &lead, before, LeadGone::MachineAway, false);
    state.status.lead = Some(lead);
    state.status.roles.lead_change = Some(change);
    let place = "murmur chose desk, as it is the most reliable.";
    state.status.roles.lead_place = Some(place.into());
    let mut stage = listed(state);
    stage.room("home");
    shows(
        &stage,
        &[
            "laptop cannot be reached",
            "the most reliable",
            "Notes for the next lead",
        ],
    );
    stage.reach("Show the notes");
    let ask = RoomAsk::LeadNotes {
        from: Sender::User,
        text: None,
    };
    assert_eq!(last(&stage), Some(Request::Room(ask)));
}
