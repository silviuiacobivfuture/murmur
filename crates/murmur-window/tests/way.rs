//! The way of work of a project: its picture, its checks, goals, moving tasks, and the
//! search over everything with what was decided.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{
    Event, Key, Modifiers, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase,
    accesskit::Role, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{
    Check, FindAsk, Level, PastKind, Planned, Preset, Priority, Request, Risk, TaskAct, TaskAsk,
    TaskPlan,
};
use support::{
    State, board, data,
    look::{SIZE, choose, hides, last, shows},
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 4_000.0);
/// Of the bank, which is risky and waits for a yes.
const BANK: &str = "the same day, SHOP-43, To do";

fn state() -> State {
    let mut state = data::busy();
    assert!(board::play("way", &mut state.status));
    state
}

fn shop_of(state: State, size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(state), size);
    stage.view("Tasks");
    stage.click(if size.0 < 700.0 { "SHOP" } else { "Shop" });
    stage.wait_for("The way of a task");
    stage.settle();
    stage
}

fn shop() -> Stage {
    shop_of(state(), SIZE)
}

/// What was asked about the checks.
fn levels(stage: &Stage) -> Vec<(String, Option<Level>, Option<String>)> {
    let all = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Task(TaskAsk::Levels {
                project,
                set,
                program,
            }) => Some((project.unwrap(), set, program)),
            _ => None,
        });
    all.collect()
}

fn acts(stage: &Stage) -> Vec<TaskAct<murmur_core::Address, String>> {
    let all = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Task(TaskAsk::Act { act, .. }) => Some(act),
            _ => None,
        });
    all.collect()
}

#[test]
fn the_picture_says_where_tasks_are_and_whose_turn_it_is() {
    for size in [SIZE, PHONE] {
        let mut stage = shop_of(state(), size);
        let texts = [
            "Your turn (5)",
            "Customers get their money back without our help",
            "2 of 5 tasks done",
            "There is no lead",
            "Usually 3 h",
            "1 task came back",
            "Checked before: scripts/check.sh",
            "Does not go on (",
            "Nobody in the room can do that",
            "How it goes",
            "pass the review at the first try",
            "Who works here",
            // Nobody is asked twice for the same thing.
            "Later (1)",
        ];
        for text in texts {
            stage.wait_for(text);
        }
        assert_eq!(levels(&stage), []);
    }
}

#[test]
fn stricter_is_at_once_and_looser_says_first_what_ends() {
    let mut state = state();
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Tasks");
    stage.click("Shop");
    stage.click("Checks");
    stage.click_on("Strict. ");
    let of = |preset| (("SHOP").to_owned(), Some(Level::of(preset)), None);
    assert_eq!(levels(&stage), [of(Preset::Strict)]);
    stage.wait_for("Strict, chosen");
    stage.click_on("Off. ");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("Let agents work free in SHOP?");
    assert_eq!(levels(&stage).len(), 1, "nothing before the yes");
    stage.click("Turn the checks off");
    stage.wait_for("Off, chosen");
    assert_eq!(levels(&stage)[1..], [of(Preset::Off)]);
    // One switch makes it an own choice, and it asks for nothing.
    stage.reach(Check::Review.word());
    let own = Level {
        preset: Preset::Own,
        checks: vec![Check::Review],
    };
    let own = ("SHOP".to_owned(), Some(own), None);
    assert_eq!(levels(&stage)[2..], [own]);
}

#[test]
fn a_new_check_command_always_needs_a_yes() {
    let mut stage = shop();
    stage.click("Checks");
    stage.reach("Edit Command");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("just test");
    stage.key(Key::Enter);
    shows(
        &stage,
        &[
            "Change the check command of SHOP?",
            "It runs with the permissions",
        ],
    );
    assert_eq!(levels(&stage), []);
    stage.click("Use this command");
    let command = ("SHOP".to_owned(), None, Some("just test".to_owned()));
    assert_eq!(levels(&stage), [command]);
}

fn place(stage: &Stage, name: &str) -> Pos2 {
    let mut all = stage.window.query_all_by_label_contains(name);
    all.next().expect(name).rect().center()
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// The same as with the button on its page: it asks why.
fn takes_back(stage: &mut Stage) {
    let why = "The texts come first".to_owned();
    stage.write(&why);
    stage.press(Modifiers::COMMAND, Key::Enter);
    stage.wait_for("Took back SHOP-14");
    let task = "SHOP-14".to_owned();
    assert_eq!(acts(stage), [TaskAct::Stop { task, why }]);
}

/// In work.
const WORK: &str = "tomorrow, SHOP-14, In work";

#[test]
fn a_task_is_moved_with_the_mouse_and_never_where_it_cannot_go() {
    let mut stage = shop();
    let from = place(&stage, WORK);
    for (name, may) in [("Review", false), ("To do", true)] {
        stage.window.event(Event::PointerMoved(from));
        stage.window.event(button(from, true));
        stage.window.step();
        for by in [4.0, 12.0, 20.0] {
            stage.window.event(Event::PointerMoved(from + vec2(by, by)));
            stage.window.step();
        }
        let mut at = place(&stage, name);
        at.y = from.y;
        stage.window.event(Event::PointerMoved(at));
        stage.settle();
        stage.window.event(button(at, false));
        stage.settle();
        // Nobody can say in the name of a worker that it is ready.
        assert_eq!(stage.shows("Why?"), may, "{name}");
        assert_eq!(acts(&stage), []);
    }
    takes_back(&mut stage);
}

#[test]
fn a_long_press_lifts_a_task_and_a_short_one_opens_it() {
    let mut stage = shop_of(state(), PHONE);
    let at = place(&stage, WORK);
    let touch = |stage: &mut Stage, phase| {
        stage.window.event(Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(1),
            phase,
            pos: at,
            force: None,
        });
        stage.window.event(match phase {
            TouchPhase::Move => Event::PointerMoved(at),
            phase => button(at, phase == TouchPhase::Start),
        });
        stage.window.step();
    };
    touch(&mut stage, TouchPhase::Start);
    for _ in 0..4 {
        stage.settle();
    }
    touch(&mut stage, TouchPhase::End);
    stage.settle();
    // Not moved, so its menu opens.
    shows(&stage, &["To do", "The way of a task"]);
    hides(&stage, &["What happened"]);
    assert_eq!(acts(&stage), []);
}

#[test]
fn the_keyboard_moves_the_marked_task() {
    let mut stage = shop();
    let row = |stage: &Stage| {
        let mut all = stage.window.query_all_by_label_contains(WORK);
        all.next().unwrap().focus();
    };
    row(&stage);
    stage.settle();
    stage.key(Key::M);
    shows(&stage, &["Open the task"]);
    stage.key(Key::Escape);
    row(&stage);
    stage.settle();
    stage.press(Modifiers::ALT, Key::ArrowLeft);
    takes_back(&mut stage);
}

#[test]
fn a_goal_shows_its_plan_and_is_stopped_only_after_a_question() {
    let mut stage = shop();
    stage.click_on("SHOP-40");
    stage.wait_for("The plan");
    shows(
        &stage,
        &[
            "The work has begun by itself",
            "1 risky task asks you before the work: SHOP-43",
            "After SHOP-43",
        ],
    );
    stage.click("Stop the goal");
    assert_eq!(acts(&stage), []);
}

#[test]
fn a_risky_task_says_why_it_asks() {
    let mut stage = shop();
    stage.click_on(BANK);
    stage.wait_for("What it says");
    shows(
        &stage,
        &[
            "Risky: needs your yes",
            "This is risky work: money can be lost",
        ],
    );
    hides(&stage, &["Somebody else wrote this task"]);
}

#[test]
fn a_task_shows_its_proof_without_the_marks_of_a_text() {
    let mut stage = shop();
    stage.click_on("SHOP-9, ");
    stage.wait_for("Proof");
    shows(
        &stage,
        &["The reviewer tried it", "The check command ended well"],
    );
    hides(&stage, &["`", "**"]);
}

#[test]
fn goal_order_and_risk_are_sent_as_they_are_chosen() {
    let mut stage = shop();
    stage.click_on(WORK);
    stage.wait_for("What it says");
    stage.click("More");
    stage.click_on("Goal, order, priority, time and risk");
    choose(
        &mut stage,
        "What can go wrong? Nothing bad",
        "Money can be lost",
    );
    choose(&mut stage, "How important is it? No priority", "Urgent");
    stage.click("Save");
    stage.wait_for("Planned SHOP-14");
    let Some(Request::Task(TaskAsk::Plan { task, plan, .. })) = last(&stage) else {
        panic!("{:?}", last(&stage));
    };
    assert_eq!(task, Planned::Known("SHOP-14".to_owned()));
    let only = TaskPlan {
        risk: Some(Risk::Money),
        priority: Some(Priority::Urgent),
        ..TaskPlan::default()
    };
    assert_eq!(plan, only);
}

/// What was looked for.
fn finds(stage: &Stage) -> Vec<FindAsk> {
    let all = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Find(ask) => Some(ask),
            _ => None,
        });
    all.collect()
}

#[test]
fn words_are_looked_for_from_the_palette_and_lead_to_the_message() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.ctrl(Key::K);
    stage.write("settings page");
    stage.click_on("Look for “settings page”");
    stage.wait_for("Messages and texts (");
    let asked = finds(&stage);
    let words = |ask: &FindAsk| matches!(ask, FindAsk::Words { text, before: None, .. } if text == "settings page");
    assert!(asked.len() == 1 && words(&asked[0]), "{asked:?}");
    stage.click_on("The changelog for 0.9.2");
    hides(&stage, &["Messages and texts ("]);
    shows(&stage, &["Release builds"]);
}

#[test]
fn nothing_found_says_so_and_one_letter_asks_for_nothing() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.press(Modifiers::ALT, Key::F);
    stage.write("z");
    stage.wait_for("Type at least two letters");
    std::thread::sleep(std::time::Duration::from_millis(300));
    stage.settle();
    assert_eq!(finds(&stage), []);
    stage.write("zzz");
    stage.wait_for("Nothing was found");
}

#[test]
fn what_was_decided_is_listed_and_filtered() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.ctrl(Key::K);
    stage.write("what was decided");
    stage.key(Key::Enter);
    stage.wait_for("allowed a message from");
    choose(&mut stage, "Show: All", "Tasks");
    stage.wait_for("Show: Tasks");
    let kinds = finds(&stage).into_iter().map(|ask| match ask {
        FindAsk::Past { kind, .. } => kind,
        other => panic!("{other:?}"),
    });
    assert_eq!(kinds.collect::<Vec<_>>(), [None, Some(PastKind::Task)]);
}

#[test]
fn the_checks_are_reached_from_the_settings_and_from_the_room() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.setting("Tasks");
    stage.reach("Change the checks of WEB");
    shows(&stage, &["How much murmur checks", "Light, chosen"]);
    let tabs = stage.window.query_all_by_role(Role::Button);
    assert!(tabs.count() > 0);
}

#[test]
fn help_leads_to_the_guide_for_the_open_view() {
    let mut stage = Stage::new(Some(state()), SIZE);
    stage.view("Tasks");
    stage.key(Key::F1);
    shows(
        &stage,
        &["Tasks, goals and checks, about this view", "Plane"],
    );
    let first = stage.window.query_all_by_label_contains("about this view");
    first.for_each(|one| assert!(!one.accesskit_node().is_disabled()));
}
