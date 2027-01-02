//! The model and the effort of an agent, and its commands, from its chat.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{
    CommandRun, DriveAsk, DriveWay, Effort, GuestAct, GuestAsk, Request, RouteAsk, RunState,
    ShareAsk, ShareLevel, TuneOf,
};
use support::{
    State, data,
    look::{SIZE, seen_in, shows},
    people::OFFICE,
    shares::guest,
    stage::Stage,
    starts::{
        self,
        drive::{Driving, is_blocked, tune},
        subagents,
    },
};

const AGENT: &str = "api-refactor@desk";

fn open(stage: &mut Stage, who: &str) {
    stage.ctrl(Key::N);
    stage.write(who);
    stage.key(Key::Enter);
}

fn chat(state: State) -> Stage {
    let mut stage = Stage::new(Some(state), SIZE);
    open(&mut stage, AGENT);
    stage
}

fn change(stage: &Stage, change: impl FnOnce(&mut Driving)) {
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| change(&mut state.starting.drive));
}

/// All that was set or run.
fn asked(stage: &Stage) -> Vec<DriveAsk> {
    let all = stage.seen().into_iter();
    all.filter_map(|request| match request {
        Request::Drive(ask) if !matches!(ask, DriveAsk::Look { .. } | DriveAsk::Room) => Some(ask),
        _ => None,
    })
    .collect()
}

fn no_message_left(stage: &Stage) {
    let seen = stage.seen();
    assert!(
        !seen
            .iter()
            .any(|request| matches!(request, Request::Send { .. }))
    );
}

#[test]
fn a_slash_opens_the_commands_which_the_keys_choose() {
    let mut stage = chat(data::busy());
    stage.write("/");
    stage.wait_for("/compact");
    shows(
        &stage,
        &["/clear", "/release", "Arrows choose, Tab takes it"],
    );
    stage.write("rel");
    stage.wait_until_gone("/compact");
    stage.key(Key::Tab);
    assert!(stage.holds("/release "));
    stage.write("1.2");
    stage.key(Key::Enter);
    stage.wait_for("Runs when the turn of the agent is over");
    let all = asked(&stage);
    let [DriveAsk::Run { agent, run }] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(agent.to_string(), AGENT);
    assert_eq!(
        (&*run.command, &*run.words, &*run.conversation),
        ("release", "1.2", "ab12")
    );
    assert!(!stage.holds("/release"));
    no_message_left(&stage);
}

#[test]
fn a_space_before_the_slash_and_a_path_stay_messages() {
    let mut stage = chat(data::busy());
    for text in [" /clear", "/etc/hosts is wrong"] {
        stage.write(text);
        stage.key(Key::Enter);
        stage.settle();
    }
    assert!(asked(&stage).is_empty());
    let sent = stage.seen().into_iter();
    let sent = sent.filter(|request| matches!(request, Request::Send { .. }));
    assert_eq!(sent.count(), 2, "{:?}", stage.seen());
}

#[test]
fn what_does_not_run_from_here_says_why_and_stays() {
    let mut stage = chat(data::busy());
    stage.write("/login");
    stage.wait_for("/login");
    let state = Driving::default().state;
    assert!(is_blocked(&state, "login"), "the test needs another one");
    stage.key(Key::Enter);
    stage.wait_for("/login does not run from here.");
    assert!(stage.holds("/login"));
    assert!(asked(&stage).is_empty());
    no_message_left(&stage);
}

#[test]
fn a_refused_command_keeps_the_text() {
    let mut stage = chat(data::busy());
    let moved = starts::failure("drive.moved", "it is in another conversation", "w", "f");
    change(&stage, |drive| drive.refuse = Some(moved));
    stage.write("/context ");
    stage.wait_for("/context");
    stage.key(Key::Enter);
    stage.wait_for("/context did not run. Your text is kept");
    assert!(stage.holds("/context"));
    no_message_left(&stage);
}

#[test]
fn without_the_pin_nothing_is_shown_and_nothing_runs() {
    let mut state = data::busy();
    state.pin = Some(starts::PIN.into());
    state.status.pin_set = true;
    let mut stage = chat(state);
    assert!(!stage.shows("81k of 200k tokens"));
    stage.write("/compact");
    stage.wait_for("Your PIN shows the commands");
    stage.key(Key::Enter);
    assert!(asked(&stage).is_empty());
    stage.write(starts::PIN);
    stage.key(Key::Enter);
    stage.wait_for("81k of 200k tokens");
    assert!(stage.holds("/compact"));
}

#[test]
fn what_came_of_a_command_stands_in_the_chat() {
    let mut stage = chat(data::busy());
    stage.wait_for("81k of 200k tokens are used.");
    let failure = starts::failure("drive.lost", "nobody knows what came of it", "w", "f");
    let run = CommandRun {
        id: "r9".into(),
        command: "release".into(),
        words: "9".into(),
        at: starts::now(),
        by: None,
        state: RunState::Failed {
            failure,
            at: starts::now(),
        },
    };
    change(&stage, |drive| drive.state.runs.push(run));
    // The machine says that there is something new.
    stage.daemon.as_ref().unwrap().change(|state| {
        let facts = state.status.machines[0].facts.get_or_insert_default();
        let agent = AGENT.parse::<murmur_core::Address>().unwrap().agent;
        facts.tunes.entry(agent).or_default().mark += 1;
    });
    stage.wait_for("nobody knows what came of it");
    // The chat moves to its end first.
    stage.settle();
    stage.click("Put it in the field again");
    stage.wait_until_holds("/release 9");
}

#[test]
fn the_model_is_set_from_the_chat() {
    let mut stage = chat(data::busy());
    stage.wait_for("Model and effort of");
    stage.click("Model and effort of api-refactor@desk: sonnet, high");
    stage.wait_for("It uses sonnet, high now.");
    shows(&stage, &["It counts from the next step on."]);
    stage.pick("Model: The usual one", "Opus");
    stage.pick("Effort: The usual one", "Max");
    stage.click("Set");
    stage.wait_for("api-refactor@desk: opus, max");
    let all = asked(&stage);
    let [DriveAsk::Set { set, .. }] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(set.tune, tune("opus", Some(Effort::Max)));
    assert!(set.of == TuneOf::Agent && !set.sure);
}

#[test]
fn an_agent_starts_again_only_after_a_yes() {
    let mut state = data::busy();
    state.starting.drive.state.way = DriveWay::Restart;
    let mut stage = chat(state);
    stage.wait_for("81k of 200k tokens are used.");
    stage.write("/model opus");
    stage.key(Key::Enter);
    stage.wait_for("It keeps its conversation.");
    assert!(stage.holds("/model opus"));
    let sure = |stage: &Stage| {
        let all = asked(stage).into_iter();
        let sure = all.filter_map(|ask| match ask {
            DriveAsk::Set { set, .. } if set.sure => Some(set.tune),
            _ => None,
        });
        sure.collect::<Vec<_>>()
    };
    assert!(sure(&stage).is_empty());
    stage.click("Start it again");
    stage.wait_until_gone("It keeps its conversation.");
    // What was chosen before for the effort stays as it was.
    assert_eq!(sure(&stage), [tune("opus", None)]);
    assert!(!stage.holds("/model opus"));
}

#[test]
fn the_router_has_a_model_and_no_commands() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.setting("Agents");
    stage.wait_for("The router of this machine uses the model from its next step.");
    stage.pick("Model: The usual one", "Haiku");
    stage.settle();
    let set = stage.seen().into_iter().find_map(|request| match request {
        Request::Route(RouteAsk::Tune { tune }) => Some(tune),
        _ => None,
    });
    assert_eq!(set, Some(tune("haiku", None)));
}

#[test]
fn subagents_stand_below_their_agent_and_open_as_a_chat() {
    let mut state = data::busy();
    subagents::subagents(&mut state.status, "desk", "api-refactor");
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Chats");
    assert!(!stage.shows("Find where the login is checked"));
    stage.reach("2 subagents work, of api-refactor@desk");
    stage.reach("Subagent of api-refactor@desk: Find where the login is checked, ");
    stage.wait_for("Write to this subagent");
    stage.reach("Back");
    stage.wait_for("2 subagents work");
}

fn guest_acts(stage: &Stage) -> Vec<GuestAct> {
    let acts = seen_in(stage, OFFICE).into_iter();
    acts.filter_map(|request| match request {
        Request::Share(ShareAsk::Guest {
            guest: GuestAsk::Act(act),
            ..
        }) => Some(act),
        _ => None,
    })
    .collect()
}

#[test]
fn full_access_runs_commands_at_somebody_else() {
    let mut stage = Stage::new(Some(guest(ShareLevel::Full)), SIZE);
    stage.view("Rooms");
    stage.reach("Open the Room of ann, ");
    stage.reach("Open docs, ");
    let field = "Message to docs@laptop, for ann";
    stage.window.get_by_label(field).click();
    stage.settle();
    stage.write("/context ");
    stage.wait_for("/context");
    stage.key(Key::Enter);
    stage.settle();
    let acts = guest_acts(&stage);
    assert!(
        matches!(&acts[..], [GuestAct::Run { agent, run }] if agent.as_str() == "docs" && run.command == "context"),
        "{acts:?}"
    );
}

#[test]
fn less_access_has_no_field_and_no_commands() {
    for level in [ShareLevel::View, ShareLevel::Answer] {
        let mut stage = Stage::new(Some(guest(level)), SIZE);
        stage.view("Rooms");
        stage.reach("Open the Room of ann, ");
        stage.reach("Open docs, ");
        assert!(!stage.shows("81k of 200k tokens"));
        stage.write("/context ");
        stage.key(Key::Enter);
        assert!(guest_acts(&stage).is_empty());
    }
}
