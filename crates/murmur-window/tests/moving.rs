//! The map in Rooms: who is there, and taking an agent to another room.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{self, Event, Key, PointerButton, Pos2, TouchPhase, accesskit::Role, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{ArrangeAsk, ControlAsk, Request, Secret};
use support::{
    State, crowd, data,
    look::{hides, last, listed, seen_in, shows, wait_until_steady},
    managed,
    people::{HOME, shared},
    stage::Stage,
};

const SHOP: &str = "000000000000000000000000ffee0001";
const REVIEWER: &str = "Code reviewer, reviewer@desk";

/// Three machines in five rooms.
fn plain() -> State {
    let mut state = data::busy();
    managed::managed(&mut state.status);
    crowd::rooms(&mut state.status, 5);
    state.status.approvals.clear();
    state.status.changes.clear();
    state
}

/// The map is below the list of rooms.
fn steady(mut stage: Stage) -> Stage {
    stage.wait_for("Nothing waits for you");
    stage.view("Rooms");
    stage.settle();
    stage
}

fn to_shop(agent: &str) -> Request {
    Request::Arrange(ArrangeAsk::MoveAgent {
        agent: agent.parse().unwrap(),
        to: SHOP.into(),
    })
}

fn far(machine: &str, agent: &str, password: Option<&str>) -> Request {
    Request::Control(ControlAsk::Do {
        machine: machine.parse().unwrap(),
        room: None,
        change: Box::new(to_shop(agent)),
        sure: false,
        password: password.map(|word| Secret(word.into())),
    })
}

fn place(stage: &Stage, name: &str) -> Pos2 {
    let mut all = stage.window.query_all_by_label_contains(name);
    all.next_back().expect(name).rect().center()
}

/// The one on the map, and not one in a list above it. Below the window's edge no
/// pointer reaches it.
fn on_map(stage: &Stage, name: &str) -> Pos2 {
    let named = |node: &egui_kittest::Node<'_>| {
        let label = node.accesskit_node().label();
        label.is_some_and(|label| label.starts_with(name))
    };
    let mut all = stage.window.query_all_by_role(Role::Button).filter(named);
    let at = all.next().expect(name).rect().center();
    let window = stage.window.ctx.content_rect();
    assert!(window.contains(at), "{name:?} is at {at}, not in {window}");
    at
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn lift(stage: &mut Stage, from: Pos2) {
    stage.window.event(Event::PointerMoved(from));
    let press = button(from, PointerButton::Primary, true);
    stage.window.event(press);
    stage.window.step();
    for by in [4.0, 12.0, 20.0] {
        stage.window.event(Event::PointerMoved(from + vec2(by, by)));
        stage.window.step();
    }
    stage.settle();
}

fn drop_at(stage: &mut Stage, at: Pos2) {
    stage.window.event(Event::PointerMoved(at));
    stage.settle();
    let release = button(at, PointerButton::Primary, false);
    stage.window.event(release);
    stage.settle();
}

fn touch(stage: &mut Stage, phase: TouchPhase, pos: Pos2) {
    stage.window.event(Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    });
    match phase {
        TouchPhase::Start => stage
            .window
            .event(button(pos, PointerButton::Primary, true)),
        TouchPhase::Move => stage.window.event(Event::PointerMoved(pos)),
        _ => {
            let release = button(pos, PointerButton::Primary, false);
            stage.window.event(release);
            stage.window.event(Event::PointerGone);
        }
    }
    stage.window.step();
}

#[test]
fn the_map_says_who_works_and_leads_to_everybody() {
    let mut stage = steady(listed(plain()));
    shows(
        &stage,
        &[
            "Agents in home",
            "Machine desk",
            "Code reviewer, reviewer@desk",
            "Other rooms",
            "shop",
        ],
    );
    hides(&stage, &["Working now"]);
    let at = on_map(&stage, REVIEWER);
    lift_nothing(&mut stage, at);
    shows(&stage, &["Write to Code reviewer"]);
}

/// Presses and lets go without moving.
fn lift_nothing(stage: &mut Stage, at: Pos2) {
    stage.window.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        let event = button(at, PointerButton::Primary, pressed);
        stage.window.event(event);
        stage.window.step();
    }
    stage.settle();
}

#[test]
fn an_agent_is_dragged_to_a_room_after_the_sheet_and_comes_back() {
    let mut state = plain();
    state.elsewhere = vec![(SHOP.into(), plain())];
    let mut stage = steady(listed(state));
    let from = on_map(&stage, REVIEWER);
    lift(&mut stage, from);
    shows(&stage, &["Move Code reviewer to", "Let go anywhere else"]);
    let to = place(&stage, "shop");
    drop_at(&mut stage, to);
    shows(
        &stage,
        &[
            "Move Code reviewer to shop?",
            "Who can reach it",
            "They stay in home",
        ],
    );
    // Nothing happened yet.
    assert_eq!(last(&stage), None);
    stage.click("Move");
    stage.wait_for("Code reviewer is in shop now");
    assert_eq!(last(&stage), Some(to_shop("reviewer")));
    hides(&stage, &["Move Code reviewer to shop?"]);
    stage.click("Undo");
    wait_until_steady(&mut stage);
    // The room where it is now sends it back.
    let back = Request::Arrange(ArrangeAsk::MoveAgent {
        agent: "reviewer".parse().unwrap(),
        to: HOME.into(),
    });
    assert_eq!(seen_in(&stage, SHOP), [back]);
}

#[test]
fn a_dragged_agent_stays_with_escape_and_when_it_is_dropped_anywhere() {
    let mut stage = steady(listed(plain()));
    let from = on_map(&stage, REVIEWER);
    lift(&mut stage, from);
    shows(&stage, &["Move Code reviewer to"]);
    stage.key(Key::Escape);
    hides(&stage, &["Move Code reviewer to"]);
    let release = button(from, PointerButton::Primary, false);
    stage.window.event(release);
    stage.settle();
    shows(&stage, &["Agents in home"]);

    lift(&mut stage, from);
    drop_at(&mut stage, from + vec2(30.0, 0.0));
    // It neither moves nor opens.
    shows(&stage, &["Agents in home"]);
    hides(&stage, &["Move Code reviewer to", "Write to Code reviewer"]);
    assert_eq!(last(&stage), None);
}

/// As long as a long press takes. The time of the window goes on with its frames.
fn rest(stage: &mut Stage) {
    for _ in 0..3 {
        stage.settle();
    }
}

#[test]
fn a_finger_scrolls_at_once_and_lifts_after_a_moment() {
    let mut stage = steady(Stage::new(Some(plain()), (390.0, 1_800.0)));
    let from = on_map(&stage, REVIEWER);
    touch(&mut stage, TouchPhase::Start, from);
    touch(&mut stage, TouchPhase::Move, from + vec2(0.0, 40.0));
    rest(&mut stage);
    hides(&stage, &["Move Code reviewer to"]);
    touch(&mut stage, TouchPhase::End, from + vec2(0.0, 40.0));
    stage.settle();

    let from = on_map(&stage, REVIEWER);
    touch(&mut stage, TouchPhase::Start, from);
    rest(&mut stage);
    shows(&stage, &["Move Code reviewer to"]);
    let to = place(&stage, "shop");
    touch(&mut stage, TouchPhase::Move, to);
    stage.settle();
    touch(&mut stage, TouchPhase::End, to);
    stage.settle();
    shows(&stage, &["Move Code reviewer to shop?"]);
}

#[test]
fn a_long_press_without_a_move_opens_the_menu() {
    let mut stage = steady(Stage::new(Some(plain()), (390.0, 1_800.0)));
    let from = on_map(&stage, REVIEWER);
    touch(&mut stage, TouchPhase::Start, from);
    rest(&mut stage);
    touch(&mut stage, TouchPhase::End, from);
    stage.settle();
    let item = Role::MenuItem;
    let moves = stage.window.get_by_role_and_label(item, "Move to a room");
    moves.click();
    stage.settle();
    shows(&stage, &["Move Code reviewer to which room?"]);
}

#[test]
fn the_keyboard_asks_for_the_agent_and_the_room() {
    let mut stage = steady(listed(plain()));
    stage.key(Key::M);
    shows(&stage, &["Which agent moves?"]);
    let row = stage.window.get_all_by_label_contains(REVIEWER).last();
    row.unwrap().click();
    stage.settle();
    shows(&stage, &["Move Code reviewer to which room?"]);
    choose_shop(&mut stage);
    shows(&stage, &["Move Code reviewer to shop?"]);
    stage.click("Another room");
    shows(&stage, &["Move Code reviewer to which room?"]);
    stage.key(Key::Escape);
    hides(&stage, &["Move Code reviewer to which room?"]);
    assert_eq!(last(&stage), None);
}

#[test]
fn a_move_that_failed_says_why_and_can_be_tried_again() {
    let mut state = plain();
    state.refuse = Some(data::failure(
        "arrange.no_room",
        "this machine is not in that room",
        "it left the room",
        "choose another room",
    ));
    let mut stage = steady(listed(state));
    open_sheet(&mut stage, REVIEWER);
    stage.click("Move");
    stage.wait_for("it left the room");
    shows(&stage, &["Move Code reviewer to shop?", "Try again"]);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.refuse = None);
    stage.settle();
    stage.click("Try again");
    stage.wait_for("Code reviewer is in shop now");
}

/// In the sheet, which lies above the map.
fn choose_shop(stage: &mut Stage) {
    // For an agent of desk, another room with this name follows, which desk does not serve
    // yet. `garden` is there then as well.
    let further = |name| stage.window.query_all_by_role_and_label(Role::Button, name);
    let place = usize::from(further("garden").next().is_some());
    further("shop").rev().nth(place).unwrap().click();
    stage.settle();
}

fn open_sheet(stage: &mut Stage, agent: &str) {
    stage.key(Key::M);
    let row = stage.window.get_all_by_label_contains(agent).last();
    row.unwrap().click();
    stage.settle();
    choose_shop(stage);
}

#[test]
fn another_machine_can_want_the_password_once_more() {
    let mut state = plain();
    state.refuse = Some(data::failure(
        "control.password_needed",
        "this needs your murmur password",
        "only you know it",
        "enter it",
    ));
    let mut stage = steady(listed(state));
    open_sheet(&mut stage, "frontend@laptop");
    shows(&stage, &["This is done on laptop."]);
    stage.click("Move");
    stage.wait_for("laptop wants it, because only you know it.");
    assert_eq!(last(&stage), Some(far("laptop", "frontend", None)));
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.refuse = None);
    stage.settle();
    stage.write("correct horse");
    stage.click("Move");
    stage.wait_for("is in shop now");
    let sent = far("laptop", "frontend", Some("correct horse"));
    assert_eq!(last(&stage), Some(sent));
}

#[test]
fn a_machine_that_is_off_moves_its_agent_later_unless_it_is_taken_back() {
    let mut state = plain();
    let laptop = &mut state.status.machines[1];
    assert_eq!(laptop.name.as_str(), "laptop");
    laptop.online = false;
    let mut stage = steady(listed(state));
    open_sheet(&mut stage, "frontend@laptop");
    shows(&stage, &["laptop is offline", "for up to 7 days"]);
    stage.click("Move");
    stage.wait_for("Moves that wait");
    shows(&stage, &["moves to shop when laptop is back"]);
    stage.click_on("Take back the move of");
    wait_until_steady(&mut stage);
    hides(&stage, &["Moves that wait"]);
    let id = "0a".into();
    let back = Request::Control(ControlAsk::TakeBack { id });
    assert_eq!(last(&stage), Some(back));
}

#[test]
fn an_agent_of_another_human_stays() {
    let mut stage = listed(shared());
    stage.view("Rooms");
    let at = on_map(&stage, "Frontend: settings page");
    lift(&mut stage, at);
    shows(&stage, &["Only bob can move it"]);
    let to = place(&stage, "Only bob can move it");
    drop_at(&mut stage, to);
    hides(&stage, &["Move Frontend: settings page to office?"]);
    assert_eq!(last(&stage), None);
}

#[test]
fn many_agents_that_do_nothing_are_behind_one_line() {
    let mut state = plain();
    crowd::fill(&mut state.status, 50);
    let mut stage = steady(listed(state));
    shows(&stage, &["offline on desk"]);
    let folded = stage.window.query_all_by_role(Role::Button).count();
    stage.click_on("offline on desk");
    shows(&stage, &["Show fewer on desk"]);
    let open = stage.window.query_all_by_role(Role::Button).count();
    assert!(open > folded + 3, "{folded} and then {open}");
}
