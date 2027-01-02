//! A lead that is away, and which machine serves the page.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    ClaudeThere, LeadChange, LeadGone, LeadLack, Leading, NextLead, PageAsk, Request, RoomAsk,
    Sender, Tools,
};
use support::{
    State, cards,
    look::{SIZE, choose, hides, last, listed, shows},
    stage::Stage,
};

#[test]
fn each_way_on_without_an_lead_is_offered_where_it_is_possible() {
    let mut stage = listed(cards::away(true, Some(cards::not_logged_in())));
    shows(
        &stage,
        &[
            "The lead is away",
            "docs@desk · for 7 min",
            "The last start did not work",
            "Claude Code is not logged in [start.not_logged_in]",
            "Start a new one",
        ],
    );
    // No list of machines: the sheet asks for what is missing.
    hides(&stage, &["does not allow it yet", "build-box is offline"]);
    let agent = "docs@desk".parse().unwrap();
    stage.click("Start it again");
    assert_eq!(last(&stage), Some(Request::RestartAgent { agent }));
    choose(&mut stage, "Choose another agent as lead", "Code reviewer");
    let agent = "reviewer@desk".parse().unwrap();
    assert_eq!(last(&stage), Some(Request::SetLead { agent }));
    stage.click("Start a new one");
    shows(&stage, &["New lead"]);
}

#[test]
fn waiting_ends_the_question() {
    let mut state = cards::away(false, None);
    cards::forbid(&mut state.status);
    let mut stage = listed(state);
    // A yes that is missing is no reason: the sheet asks for it.
    shows(&stage, &["Start a new one"]);
    hides(&stage, &["Start it again", "You have to allow that once."]);
    stage.click("Wait for it");
    assert_eq!(last(&stage), Some(Request::WaitForLead));
    shows(&stage, &["Nothing waits for you"]);
    stage.room("home");
    let last = stage.window.get_by_label("You are waiting for the lead");
    last.scroll_to_me();
    stage.settle();
    shows(&stage, &["Choose another agent as lead"]);
    hides(&stage, &["Wait for it"]);
}

fn removed(state: &mut State) {
    if let Leading::Away { removed, .. } = &mut state.status.roles.leading {
        *removed = true;
    }
}

#[test]
fn a_removed_lead_is_not_away() {
    let mut state = cards::away(false, None);
    removed(&mut state);
    let mut stage = listed(state);
    shows(
        &stage,
        &[
            "This room has no lead",
            "You removed docs@desk 7 min ago",
            "Nobody gives out work here now.",
            "Choose another agent",
        ],
    );
    hides(&stage, &["The lead is away", "Wait for it"]);
    stage.click("Start a new lead");
    shows(&stage, &["New lead"]);
}

#[test]
fn if_no_machine_can_start_one_each_has_its_own_button() {
    let mut state = cards::away(false, None);
    removed(&mut state);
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
            "No machine can start a new one now",
            "Claude Code on desk does not know murmur",
            "Copy murmur plugin install",
        ],
    );
    // Nobody is there to choose, so there is no such button.
    hides(&stage, &["Start a new lead", "Choose another agent"]);
}

/// The sheet that removes the lead of the room asks who leads next.
fn removing() -> Stage {
    let mut state = support::data::busy();
    state.status.lead = Some("api-refactor@desk".parse().unwrap());
    let mut stage = Stage::new(Some(state), SIZE);
    stage.about("api-refactor@desk");
    stage.act("More for api-refactor@desk", "Remove from the room");
    shows(&stage, &["Who leads next?", "It is the lead."]);
    stage
}

fn dismissed(stage: &Stage) -> Vec<Option<NextLead>> {
    let next = |request| match request {
        Request::DismissAgent { next, .. } => Some(next),
        _ => None,
    };
    stage.seen().into_iter().filter_map(next).collect()
}

#[test]
fn removing_the_lead_asks_who_leads_next() {
    let mut stage = removing();
    stage.click("Remove agent");
    assert_eq!(dismissed(&stage), [], "first somebody is chosen");
    stage.reach("Nobody for now");
    stage.click("Remove agent");
    assert_eq!(dismissed(&stage), [Some(NextLead::Nobody)]);

    let mut stage = removing();
    stage.reach("Start a new lead");
    stage.click("Go on");
    shows(&stage, &["New lead"]);
    assert_eq!(dismissed(&stage), [], "it stays until there is a new one");
}

#[test]
fn only_the_owner_of_a_room_chooses_another_lead() {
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
    shows(&stage, &["The lead is away", "who alone decides about it"]);
    hides(
        &stage,
        &["Wait for it", "Start it again", "Start a new one"],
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
    shows(&stage, &["murmur found nobody to lead", "murmur pin set"]);

    let mut state = cards::quiet();
    let lead = "docs@desk".parse().unwrap();
    let before = "api@laptop".parse().unwrap();
    let change = LeadChange::new(5, &lead, before, LeadGone::MachineAway, false);
    state.status.lead = Some(lead);
    state.status.roles.lead_change = Some(change);
    let mut stage = listed(state);
    stage.room("home");
    shows(
        &stage,
        &["laptop cannot be reached", "Notes for the next lead"],
    );
    stage.reach("Show the notes");
    let ask = RoomAsk::LeadNotes {
        from: Sender::User,
        text: None,
    };
    assert_eq!(last(&stage), Some(Request::Room(ask)));
}
