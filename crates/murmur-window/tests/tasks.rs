//! Tasks, Plane, different versions and new ones, as the Human uses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role as Kind};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{
    Finisher, Mark, NamedAct, PlaneAsk, Request, Sender, TaskAct, TaskAsk, UpdateAnswer, UpdateAsk,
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
    stage.view("Settings");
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
    choose(&mut stage, "Project: All projects", "WEB");
    hides(&stage, &["SHOP-9, "]);
    choose(&mut stage, "Project: WEB", "All projects");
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
    hides(&stage, &["May your agents do"]);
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

/// The dots in the field, or nothing.
fn typed_key(stage: &Stage) -> String {
    let field = stage.window.get_by_role(Kind::TextInput);
    field.accesskit_node().value().unwrap_or_default()
}

fn to_the_key(stage: &mut Stage) {
    stage.open_plane();
    stage.key(Key::Enter);
    stage.write("plane.example.com/shop/projects/");
    stage.key(Key::Enter);
    shows(stage, &["Invite it to Plane"]);
    stage.click("Open the members");
    stage.click("Go on");
    shows(stage, &["It is kept encrypted on"]);
}

#[test]
fn plane_is_connected_and_the_key_is_gone_afterwards() {
    let mut stage = stage(&[]);
    to_the_key(&mut stage);
    let opened = stage.wishes.lock().unwrap().opened.clone();
    assert_eq!(opened, ["https://plane.example.com/shop/settings/members"]);
    stage.write(board::OWN_KEY);
    hides(&stage, &[board::OWN_KEY]);
    assert!(!stage.holds(board::OWN_KEY), "it is a secret");
    stage.key(Key::Enter);
    stage.wait_for("This is your own account");
    assert!(!enabled(&stage, "Connect"));
    stage.click("I know that, and want to use it");
    choose(&mut stage, "Who are you there: Choose", "Ann");
    stage.click("Connect");
    stage.wait_for("Last answer");
    let Some(Request::Plane(PlaneAsk::Connect { key, you, .. })) = last(&stage) else {
        panic!("{:?}", last(&stage));
    };
    assert_eq!(
        (key.0.as_str(), you.unwrap().name.as_str()),
        (board::OWN_KEY, "Ann")
    );
    // Neither shown nor kept for another try.
    stage.click("Use another key");
    assert_eq!(typed_key(&stage), "");
}

#[test]
fn a_wrong_key_says_what_to_do_and_leaving_forgets_it() {
    let mut stage = stage(&[]);
    to_the_key(&mut stage);
    stage.write("plane_api_wrong");
    stage.key(Key::Enter);
    stage.wait_for("Plane does not accept this key");
    shows(&stage, &["make a new key in Plane"]);
    stage.view("Agents");
    stage.open_plane();
    hides(&stage, &["Plane does not accept this key"]);
    assert_eq!(typed_key(&stage), "");
    // Nor does undoing bring it back.
    stage.press(eframe::egui::Modifiers::COMMAND, Key::Z);
    assert_eq!(typed_key(&stage), "");
}

#[test]
fn a_locked_window_asks_for_the_pin_before_the_key_goes_out() {
    let mut state = state(&[]);
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = Stage::new(Some(state), SIZE);
    to_the_key(&mut stage);
    stage.write(board::KEY);
    stage.key(Key::Enter);
    let checks = |stage: &Stage| {
        let all = stage.seen();
        let is_check = |one: &&Request| matches!(one, Request::Plane(PlaneAsk::Check { .. }));
        all.iter().filter(is_check).count()
    };
    assert_eq!(checks(&stage), 0);
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("The key is that of");
    assert_eq!(checks(&stage), 1);
}

#[test]
fn disconnecting_says_what_stays() {
    let mut stage = stage(&["tasks"]);
    stage.open_plane();
    shows(&stage, &["The key is on", "Projects of your agents"]);
    stage.click("Look what it opens");
    stage.wait_for("It also opens projects that no agent uses");
    stage.click("Disconnect");
    shows(
        &stage,
        &["The key is deleted on", "all tasks stay in Plane"],
    );
    let mut all = stage.window.get_all_by_label("Disconnect");
    all.next_back().unwrap().click();
    drop(all);
    stage.wait_for("Plane is disconnected");
    assert_eq!(last(&stage), Some(Request::Plane(PlaneAsk::Disconnect)));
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
    assert!(top("loads and checks 0.4.1") < top("Waiting for you"));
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
    fits(&stage, "Home");
    stage.view("Tasks");
    fits(&stage, "Tasks");
    stage.click_on("SHOP-9, ");
    stage.wait_for("SHOP-9");
    fits(&stage, "Task");
    stage.open_plane();
    fits(&stage, "Plane");
}
