//! Tasks, Plane, different versions and new ones, as the Human uses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{
    Finisher, Mark, NamedAct, Request, Sender, TaskAct, TaskAsk, UpdateAnswer, UpdateAsk,
};
use support::{
    State, board, data,
    look::{SIZE, choose, enabled, hides, last, shows},
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 844.0);

fn state(scenes: &[&str]) -> State {
    let mut state = data::busy();
    // Nothing else waits.
    state.history.clear();
    state.status.approvals.clear();
    state.status.questions.clear();
    state.status.dialogs.clear();
    for scene in scenes {
        assert!(board::play(scene, &mut state.status), "{scene}");
    }
    state
}

fn stage(scenes: &[&str]) -> Stage {
    Stage::new(Some(state(scenes)), SIZE)
}

fn status(stage: &Stage) -> murmur_proto::Status {
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.state.lock().unwrap().status.clone()
}

/// What was done to tasks, without looking at them.
fn acts(stage: &Stage) -> Vec<NamedAct> {
    let act = |request| match request {
        Request::Task(TaskAsk::Act { from, act, .. }) => {
            assert_eq!(from, Sender::User);
            Some(act)
        }
        _ => None,
    };
    stage.seen().into_iter().filter_map(act).collect()
}

#[test]
fn tasks_are_off_until_plane_is_connected() {
    let mut stage = stage(&[]);
    // Who never used them finds the way there.
    stage.view("Tasks");
    shows(&stage, &["Tasks are off", "Connect Plane"]);
    stage.setting("Tasks");
    shows(&stage, &["Tasks and Plane", "Off until you connect it"]);
    stage.open_plane();
    shows(
        &stage,
        &["Give murmur an account of its own", "Your own account"],
    );
    let asked = |request: &Request| matches!(request, Request::Plane(_) | Request::Task(_));
    assert!(
        !stage.seen().iter().any(asked),
        "nothing goes out by itself"
    );
}

#[test]
fn what_needs_the_human_is_first_and_only_the_possible_is_offered() {
    let mut stage = stage(&["tasks"]);
    stage.view("Tasks");
    shows(&stage, &["Needs you (", "Does not go on (", "Later ("]);
    stage.click("Website");
    hides(&stage, &["SHOP-9, "]);
    stage.click("All tasks");
    stage.click_on("SHOP-9, ");
    stage.wait_for("What happened");
    // Always with the machine.
    shows(&stage, &["desk", "Result", "Who else can do something"]);
    hides(&stage, &["Allow"]);
    assert!(enabled(&stage, "Give back"));
    stage.click("Give back");
    // The sheet is above the task, whose button has the same name.
    let mut all = stage
        .window
        .get_all_by_role_and_label(Kind::Button, "Give back");
    let send = all.next_back().unwrap();
    assert!(send.accesskit_node().is_disabled(), "it needs words");
    drop(all);
    stage.write("The button is missing on phones");
    stage.press(eframe::egui::Modifiers::COMMAND, Key::Enter);
    stage.wait_for("Gave back SHOP-9");
    let missing = "The button is missing on phones".to_owned();
    let task = "SHOP-9".to_owned();
    assert_eq!(acts(&stage), [TaskAct::GiveBack { task, missing }]);
}

#[test]
fn escape_leads_back_from_a_task_and_no_letter_acts_on_it() {
    let mut stage = stage(&["tasks"]);
    stage.view("Tasks");
    stage.click_on("SHOP-9, ");
    stage.wait_for("What happened");
    for key in [Key::Y, Key::A, Key::F, Key::N] {
        stage.key(key);
        stage.key(Key::Escape);
        if !stage.shows("What happened") {
            stage.click_on("SHOP-9, ");
        }
    }
    assert_eq!(acts(&stage), []);
    stage.key(Key::Escape);
    shows(&stage, &["Needs you ("]);
}

#[test]
fn a_task_is_given_only_to_workers_of_its_project() {
    let mut stage = stage(&["tasks"]);
    stage.view("Tasks");
    stage.click_on("SHOP-22, ");
    stage.click("Give to an agent");
    let status = status(&stage);
    let agent = |place: usize| &status.settings.agents[place].agent;
    let (worker, reviewer, of_another) = (agent(0), agent(2), agent(3));
    shows(&stage, &[&format!(", {worker}, ")]);
    for other in [reviewer, of_another] {
        hides(&stage, &[&format!(", {other}, ")]);
    }
    stage.click_on(&format!(", {worker}, "));
    stage.press(eframe::egui::Modifiers::COMMAND, Key::Enter);
    stage.wait_for("Gave SHOP-22");
    let [TaskAct::Give { to, .. }] = &acts(&stage)[..] else {
        panic!("{:?}", acts(&stage));
    };
    assert_eq!(to, worker);
}

#[test]
fn a_doubt_about_a_new_task_keeps_what_was_typed() {
    let mut stage = stage(&["tasks"]);
    stage.view("Tasks");
    stage.click("New task");
    stage.write("Customers can pay by card");
    for text in ["They ask for it", "An order was paid by card"] {
        stage.key(Key::Tab);
        stage.write(text);
    }
    assert!(!enabled(&stage, "Create the task"), "which project?");
    choose(&mut stage, "Project: Choose", "SHOP");
    stage.click("Create the task");
    stage.wait_for("there are similar tasks");
    assert!(stage.holds("They ask for it"));
    stage.click("Do it anyway");
    stage.wait_for("Created the task");
    hides(&stage, &["Do it anyway"]);
    let sure = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            Request::Task(TaskAsk::Act { sure, .. }) => Some(sure),
            _ => None,
        });
    assert_eq!(sure.collect::<Vec<_>>(), [false, true]);
}

#[test]
fn a_new_task_goes_to_the_chosen_agent_with_one_press() {
    let mut stage = stage(&["tasks"]);
    let worker = status(&stage).settings.agents[0].agent.clone();
    stage.view("Tasks");
    stage.click("New task");
    stage.write("People can read their bills");
    for text in ["They ask for it", "A bill opens"] {
        stage.key(Key::Tab);
        stage.write(text);
    }
    choose(&mut stage, "Project: Choose", "SHOP");
    stage.click("Who does it?: The lead decides");
    stage.click_on(&format!("{}", worker.agent));
    stage.click("Create the task");
    stage.wait_for("and gave it to");
    let [TaskAct::New { later: false, .. }, TaskAct::Give { to, .. }] = &acts(&stage)[..] else {
        panic!("{:?}", acts(&stage));
    };
    assert_eq!(*to, worker);
}

#[test]
fn a_foreign_task_waits_on_home_for_a_yes() {
    let mut stage = stage(&["tasks"]);
    shows(
        &stage,
        &["May your agents do", "Somebody else wrote this task"],
    );
    std::thread::sleep(std::time::Duration::from_millis(650));
    stage.settle();
    stage.click("Allow");
    stage.wait_for("Your agents may begin SHOP-21");
    hides(&stage, &["Somebody else wrote this task"]);
    let task = "SHOP-21".to_owned();
    let text = Some(String::new());
    assert_eq!(acts(&stage), [TaskAct::Allow { task, text }]);
}

#[test]
fn what_plane_refused_waits_on_home_until_it_is_put_away() {
    let mut state = state(&["tasks"]);
    let mut tasks = state.status.tasks.iter_mut();
    let task = tasks.find(|task| task.key == "SHOP-22").unwrap();
    task.marks = vec![Mark::Refused {
        what: "It could not be cancelled in Plane, since the server said no.".into(),
        by: None,
        yours: true,
        unmade: false,
    }];
    state.status.tasks.retain(|task| task.key == "SHOP-22");
    let mut stage = Stage::new(Some(state), SIZE);
    shows(
        &stage,
        &["Plane did not take your change of", "the server said no"],
    );
    std::thread::sleep(std::time::Duration::from_millis(650));
    stage.settle();
    stage.click("Put it away");
    stage.wait_for("Put away SHOP-22");
    let (task, acts_away) = ("SHOP-22".to_owned(), vec![]);
    let expected = TaskAct::PutAway {
        task,
        acts: acts_away,
    };
    assert_eq!(acts(&stage), [expected]);
}

#[test]
fn only_the_human_finishes_where_the_room_wants_that() {
    let mut stage = stage(&["tasks", "human-finishes"]);
    let status = status(&stage);
    assert_eq!(status.settings.finisher, Finisher::Human);
    stage.view("Tasks");
    stage.click_on("SHOP-9, ");
    stage.wait_for("Only you finish the tasks of this room");
}

#[test]
fn all_machines_are_updated_at_once_and_the_progress_stays_on_top() {
    let mut stage = stage(&["tasks", "versions"]);
    shows(&stage, &["Different versions", "The newest is 0.4.1"]);
    stage.click("Update all to 0.4.1");
    stage.wait_for("loads and checks 0.4.1");
    let machines = Vec::new();
    assert_eq!(last(&stage), Some(Request::Update { machines }));
    let top = |text: &str| {
        stage
            .window
            .get_all_by_label_contains(text)
            .next()
            .unwrap()
            .rect()
            .top()
    };
    assert!(top("loads and checks 0.4.1") < top("From murmur"));
}

#[test]
fn versions_can_wait_and_are_found_again() {
    let mut stage = stage(&["versions"]);
    stage.click("Not now");
    stage.wait_for("Nothing waits for you");
    let (version, answer) = ("0.4.1".into(), UpdateAnswer::Later);
    let ask = UpdateAsk::Answer { version, answer };
    assert_eq!(last(&stage), Some(Request::Updates(ask)));
    hides(&stage, &["Update all to 0.4.1"]);
    stage.click_on("Different versions: ");
    shows(&stage, &["Update all to 0.4.1"]);
}

#[test]
fn a_new_version_can_be_skipped_and_the_look_turned_off() {
    let mut stage = stage(&["notice"]);
    shows(&stage, &["murmur 0.4.1 is there", "Tasks open faster"]);
    stage.click("Skip this version");
    stage.wait_for("Skipped 0.4.1");
    hides(&stage, &["murmur 0.4.1 is there"]);
    let mut stage = Stage::new(Some(state(&[])), (1120.0, 5_000.0));
    stage.view("Machines");
    shows(&stage, &["Look for new versions", "asks GitHub"]);
    stage.click("Look now");
    stage.wait_for("There is nothing newer");
}

#[test]
fn everything_fits_on_a_phone() {
    let mut stage = Stage::new(Some(state(&["tasks", "versions"])), PHONE);
    let fits = |stage: &Stage, what: &str| {
        let all = stage
            .window
            .query_all(egui_kittest::kittest::By::new().recursive(true));
        for node in all.filter(|node| node.accesskit_node().role() == Kind::Button) {
            let place = node.rect();
            assert!(
                place.right() <= PHONE.0 + 0.5,
                "{what}: {:?}",
                node.accesskit_node().label()
            );
        }
    };
    fits(&stage, "Inbox");
    stage.view("Tasks");
    fits(&stage, "Tasks");
    stage.click_on("SHOP-9, ");
    stage.wait_for("SHOP-9");
    fits(&stage, "Task");
    stage.open_plane();
    fits(&stage, "Plane");
}
