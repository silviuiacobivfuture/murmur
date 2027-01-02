//! The page of a room: whether it is ready, its agents by project, approvals and
//! tasks, and what an agent's own page says and changes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui;
use egui_kittest::kittest::{NodeT as _, Queryable};
use murmur_core::Policy;
use murmur_proto::{Change, ChangeAsk, Lack, Request, RoomAsk, WorkRole};
use support::{
    State, board, data,
    look::{enabled, hides, last, shows},
    people::shared,
    settings,
    stage::Stage,
};

const TALL: (f32, f32) = (1280.0, 5_000.0);

/// The room of this Human, with Plane and tasks.
fn working() -> State {
    let mut state = shared();
    assert!(board::play("tasks", &mut state.status));
    settings::own_only(&mut state.status);
    state
}

fn room(state: State) -> Stage {
    let mut stage = Stage::new(Some(state), TALL);
    stage.room("home");
    stage
}

fn about(state: State, who: &str) -> Stage {
    let mut stage = Stage::new(Some(state), TALL);
    stage.open_work(who);
    stage.click("Its settings");
    stage
}

fn previews(stage: &Stage) -> Vec<murmur_proto::NamedChange> {
    let asks = stage.seen().into_iter();
    asks.filter_map(|one| match one {
        Request::Change(ChangeAsk::Preview { change }) => Some(change),
        _ => None,
    })
    .collect()
}

fn top(stage: &Stage, text: &str) -> f32 {
    let mut all = stage.window.get_all_by_label_contains(text);
    all.next().expect(text).rect().top()
}

#[test]
fn a_room_that_is_not_ready_gets_its_lead_and_worker_there() {
    let mut state = shared();
    state.status.settings.lacks = vec![Lack::Lead, Lack::Worker];
    let mut stage = room(state);
    shows(&stage, &["Not ready", "It needs a worker, which does the"]);
    stage.pick("Choose a worker", "API refactor");
    let patch = match last(&stage) {
        Some(Request::Room(RoomAsk::Change { patch, .. })) => patch,
        other => panic!("{other:?}"),
    };
    assert_eq!(patch.roles[0].agent.to_string(), "api-refactor@desk");
    assert_eq!(patch.roles[0].roles, [WorkRole::Worker]);
    stage.pick("Choose the lead", "Code reviewer");
    let agent = "reviewer@desk".parse().unwrap();
    assert_eq!(last(&stage), Some(Request::SetLead { agent }));
    hides(&stage, &["It needs a lead"]);
    shows(&stage, &["Change the lead"]);
}

#[test]
fn a_ready_room_says_so_and_offers_nothing_to_solve() {
    let mut state = shared();
    state.status.lead = Some("reviewer@desk".parse().unwrap());
    state.status.settings.lacks = Vec::new();
    let mut stage = room(state);
    shows(&stage, &["Ready"]);
    hides(&stage, &["Not ready", "Choose a worker"]);
    stage.view("Inbox");
    hides(&stage, &["is not ready"]);
}

#[test]
fn agents_are_listed_by_project_and_those_of_others_last() {
    let mut state = working();
    state.status.settings.agents[0].project = None;
    let mut stage = room(state);
    let places = [
        "SHOP · Shop",
        "WEB · Website",
        "Without a project",
        "Of others",
    ];
    let places = places.map(|title| top(&stage, title));
    assert!(places.is_sorted(), "{places:?}");
    shows(&stage, &["Open Code reviewer, reviewer@desk", "of bob"]);
    stage.reach("Open Code reviewer");
    shows(&stage, &["What it does", "Who reaches it"]);
}

#[test]
fn an_agent_that_does_not_count_yet_is_included_with_a_button() {
    let mut state = shared();
    state.status.settings.approval = Some(Policy::Ask);
    state.status.settings.agents[1].counts = false;
    let mut stage = room(state);
    shows(&stage, &["It does not count yet for:"]);
    stage.reach("Include docs@desk");
    let asked = previews(&stage);
    assert!(
        matches!(&asked[..], [Change::Include { agent, .. }] if agent.agent.as_str() == "docs")
    );
}

#[test]
fn without_a_choice_for_the_room_nobody_is_left_out_of_it() {
    let mut state = shared();
    state.status.settings.agents[1].counts = false;
    let stage = room(state);
    shows(&stage, &["Not set"]);
    hides(&stage, &["It does not count yet for:"]);
}

#[test]
fn tasks_are_shown_by_project_and_lead_to_the_list() {
    let mut stage = room(working());
    shows(
        &stage,
        &[
            "Review 1",
            "Waits: the texts for the price list",
            "Turn off tasks",
        ],
    );
    stage.reach("Turn off tasks");
    assert_eq!(previews(&stage), [Change::RoomTasks { on: false }]);
    let mut stage = room(working());
    stage.reach("Show the way of work of SHOP");
    shows(&stage, &["SHOP-9"]);
    hides(&stage, &["WEB-3, "]);
}

#[test]
fn without_plane_the_room_leads_to_it() {
    let mut stage = room(shared());
    stage.reach("Connect Plane");
    stage.wait_for("Give murmur an account of its own");
}

#[test]
fn a_guest_sees_the_texts_and_cannot_change_them() {
    let mut state = shared();
    let office = &mut state.elsewhere[0].1;
    office.status.settings.purpose.text = "Everything about the office.".into();
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Rooms");
    stage.reach("Open office, ");
    stage.reach("What it is for");
    stage.wait_for("Everything about the office.");
    assert!(!enabled(&stage, "Edit Purpose"));
}

#[test]
fn roles_and_project_are_chosen_on_the_page_of_an_agent() {
    let mut stage = about(working(), "api-refactor@desk");
    shows(
        &stage,
        &["Splitting the login handler", "murmur asks you before"],
    );
    stage.reach("reviewer");
    let patch = match last(&stage) {
        Some(Request::Room(RoomAsk::Change { patch, .. })) => patch,
        other => panic!("{other:?}"),
    };
    assert_eq!(patch.roles[0].roles, WorkRole::ALL);
    stage.wait_for("SHOP");
    stage.pick("Project of api-refactor@desk", "No project");
    let agent = "api-refactor@desk".parse().unwrap();
    let project = None;
    assert_eq!(previews(&stage), [Change::Work { agent, project }]);
}

#[test]
fn a_project_that_is_refused_says_why_right_there() {
    let mut stage = about(working(), "api-refactor@desk");
    stage.daemon.as_ref().unwrap().change(|state| {
        state.refuse = Some(data::failure(
            "project.in_use",
            "api-refactor works on SHOP-12",
            "a task would be left without its agent",
            "take the task back first",
        ));
    });
    stage.settle();
    stage.pick("Project of api-refactor@desk", "No project");
    shows(
        &stage,
        &["api-refactor works on SHOP-12", "take the task back first"],
    );
    // It belongs to this agent alone.
    stage.open_work("docs@desk");
    stage.click("Its settings");
    hides(&stage, &["api-refactor works on SHOP-12"]);
}

#[test]
fn an_agent_says_why_it_has_no_projects_to_choose() {
    let stage = about(shared(), "docs@desk");
    shows(
        &stage,
        &["Plane is not connected, so there are no projects."],
    );
    let mut state = working();
    state.status.lead = Some("docs@desk".parse().unwrap());
    let stage = about(state, "docs@desk");
    shows(&stage, &["The lead covers all projects, so it needs none."]);
}

#[test]
fn who_reaches_an_agent_is_its_own_setting_before_that_of_the_room() {
    let mut state = shared();
    state.status.settings.approval = Some(Policy::Block);
    let stage = about(state, "reviewer@desk");
    shows(&stage, &["without asking you.", "Set for this agent."]);
    let mut state = shared();
    state.status.settings.approval = Some(Policy::Block);
    let stage = about(state, "api-refactor@desk");
    shows(&stage, &["No agent reaches it.", "Set for the room."]);
    // What does not count for it yet changes nothing.
    let mut state = shared();
    state.status.settings.approval = Some(Policy::Block);
    state.status.settings.agents[0].counts = false;
    let stage = about(state, "api-refactor@desk");
    shows(&stage, &["Nothing is set, and murmur then asks you."]);
}

#[test]
fn an_agent_of_another_human_is_only_looked_at() {
    let stage = about(shared(), "frontend@laptop");
    shows(&stage, &["Only bob decides about it."]);
    hides(&stage, &["What it does", "Its own setting"]);
}

#[test]
fn groups_are_everybody_and_the_projects() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 740.0));
    stage.ctrl(eframe::egui::Key::N);
    stage.write("@");
    shows(
        &stage,
        &[
            "@all",
            "Every agent of the room",
            "@web",
            "Agents that work on the Plane project WEB",
        ],
    );
    stage.write("all");
    stage.key(eframe::egui::Key::Enter);
    shows(&stage, &["Whole room: home", "Write to 6 agents"]);
    stage.write("Good morning");
    stage.key(eframe::egui::Key::Enter);
    let sent = stage.seen().into_iter().any(|one| {
        matches!(one, Request::Send { to: murmur_core::Recipient::Group(to), .. } if to.as_str() == "all")
    });
    assert!(sent);
    stage.reach("6 agents");
    shows(&stage, &["Overview", "Without a project"]);
}

#[test]
fn the_pin_shows_the_projects_of_plane() {
    let mut state = working();
    state.status.pin_set = true;
    let mut stage = about(state, "docs@desk");
    shows(&stage, &["Your PIN shows the projects of Plane."]);
    stage.click("Unlock");
    // The same dialog as at the top of the window.
    shows(
        &stage,
        &["Your own actions then work until the window locks again"],
    );
}

#[test]
fn the_last_agent_of_a_project_leaves_its_tasks_behind() {
    let mut state = working();
    // Only one is left in the project with open tasks.
    let mut others = state.status.settings.agents.iter_mut();
    let first = others.next().unwrap();
    let (who, key) = (first.agent.to_string(), first.project.clone().unwrap());
    for one in others.filter(|one| one.project.as_ref() == Some(&key)) {
        one.project = Some("WEB".into());
    }
    let mut stage = about(state, &who);
    stage.settle();
    stage.pick(&format!("Project of {who}"), "No project");
    let warning = format!("It is the last agent of {key}.");
    shows(&stage, &[&warning, "in Plane, and no agent here works on"]);
    let mut stage = about(working(), &who);
    stage.settle();
    stage.pick(&format!("Project of {who}"), "No project");
    hides(&stage, &["It is the last agent of"]);
}

/// What is closed says how things are, and nothing important is in it alone.
#[test]
fn the_overview_says_all_states_and_the_closed_parts_say_theirs() {
    let mut stage = Stage::new(Some(shared()), TALL);
    stage.view("Rooms");
    stage.reach("Open home, ");
    shows(
        &stage,
        &[
            "Not ready",
            "No PIN",
            "Set a PIN",
            "Without a PIN, an agent that runs commands",
            "Not set",
            "Off, Plane is not connected",
            "On any network",
            "Open Networks: On any network",
            "Open Name and leaving: Its name is home",
        ],
    );
    let meaning = [
        "Your murmur password is another thing: it is one for all your rooms and machines",
        "The PIN proves that you decide, and not a program.",
    ];
    hides(&stage, &["Leave this room", "Set, "]);
    hides(&stage, &meaning);
    stage.reach("What is this?");
    shows(&stage, &meaning);
    stage.reach("Show the networks");
    shows(&stage, &["Close Networks: ", "Every change asks for"]);
    stage.reach("Close Networks: ");
    hides(&stage, &["Every change asks for"]);
}

#[test]
fn a_forgotten_pin_is_replaced_with_the_password() {
    let mut state = shared();
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Rooms");
    stage.reach("Open home, ");
    shows(&stage, &["Set, locked"]);
    stage.reach("Change or remove the PIN");
    shows(&stage, &["Change the PIN", "Remove the PIN"]);
    stage.reach("Forgot the PIN");
    shows(
        &stage,
        &["Your murmur password replaces the PIN that you forgot"],
    );
    for text in ["a guess", data::PASSWORD] {
        for (field, typed) in [
            ("Murmur password", text),
            ("New PIN", "1234"),
            ("New PIN again", "1234"),
        ] {
            stage.click(field);
            stage.write(typed);
        }
        stage.click("Set new PIN");
        stage.settle();
        if text == "a guess" {
            shows(&stage, &["that is not the password"]);
        }
    }
    stage.wait_for("PIN changed");
    shows(&stage, &["Set, unlocked now"]);
    let daemon = stage.daemon.as_ref().unwrap().state.clone();
    assert_eq!(daemon.lock().unwrap().pin.as_deref(), Some("1234"));
}

/// The room of somebody else has no password that this Human knows.
#[test]
fn a_guest_sees_why_the_pin_cannot_be_reset() {
    let mut state = shared();
    state.elsewhere[0].1.pin = Some("4711".into());
    state.elsewhere[0].1.status.pin_set = true;
    let mut stage = Stage::new(Some(state), TALL);
    stage.view("Rooms");
    stage.reach("Open office, ");
    stage.wait_for("Set, locked");
    stage.reach("Change or remove the PIN");
    let is_offered = |name| {
        let entry = stage
            .window
            .get_by_role_and_label(egui::accesskit::Role::MenuItem, name);
        !entry.accesskit_node().is_disabled()
    };
    assert!(is_offered("Change the PIN"));
    assert!(!is_offered("Forgot the PIN"));
}
