//! How full an agent is, what is left of the plan, and a new conversation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{
    AccountKind, ContextUse, DriveAsk, Facts, PlanUse, PlanWindow, Request, Tokens,
};
use support::{
    State, data,
    look::{SIZE, shows},
    stage::Stage,
    starts,
};

const AGENT: &str = "api-refactor@desk";

/// Its context is at 84 percent, and its plan at 41 and 100.
fn filled() -> State {
    let mut state = data::busy();
    let now = starts::now();
    let machines = &mut state.status.machines;
    let desk = machines.iter_mut().find(|one| one.name.as_str() == "desk");
    let facts = desk.unwrap().facts.get_or_insert_with(Facts::default);
    let used = facts.used.get_or_insert_default();
    let name = AGENT.parse::<murmur_core::Address>().unwrap().agent;
    let tokens = Tokens {
        input: 168_000,
        ..Tokens::default()
    };
    let context = ContextUse {
        tokens,
        model: "claude-sonnet".into(),
        window: Some(200_000),
        at: now,
    };
    used.context.insert(name.clone(), context);
    let window = |kind: &str, percent| PlanWindow {
        kind: kind.into(),
        percent,
        resets: Some(now + 60 * starts::MINUTE),
    };
    let plan = PlanUse {
        kind: AccountKind::Plan,
        mark: "ab12".into(),
        windows: vec![window("five_hour", 41), window("seven_day", 100)],
        at: now,
    };
    used.plans.insert(name, plan);
    state
}

fn chat(state: State, size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(state), size);
    stage.ctrl(Key::N);
    stage.write(AGENT);
    stage.key(Key::Enter);
    stage.wait_for("Usage of api-refactor@desk.");
    stage
}

/// All that could change something in the agent.
fn asked(stage: &Stage) -> Vec<DriveAsk> {
    let all = stage.seen().into_iter();
    all.filter_map(|request| match request {
        Request::Drive(ask) if !matches!(ask, DriveAsk::Look { .. } | DriveAsk::Room) => Some(ask),
        _ => None,
    })
    .collect()
}

#[test]
fn the_bars_say_in_words_how_full_it_is_and_open_the_panel() {
    for size in [SIZE, (360.0, 740.0)] {
        let mut stage = chat(filled(), size);
        shows(
            &stage,
            &["84 percent, nearly full", "41 percent", "100 percent, full"],
        );
        stage.reach("Usage of api-refactor@desk.");
        stage.wait_for("Usage and status: api-refactor@desk");
        stage.wait_for("This conversation");
        shows(&stage, &["Today", "In all", "/home/ann/shop", "2.1.358"]);
        assert!(asked(&stage).is_empty());
    }
}

#[test]
fn without_news_the_bars_say_that_it_is_not_known() {
    let mut stage = chat(data::busy(), SIZE);
    shows(&stage, &["Plan: "]);
    stage.reach("Usage of api-refactor@desk.");
    stage.wait_for("Usage and status: api-refactor@desk");
}

#[test]
fn usage_and_status_open_from_a_command_and_from_the_menu() {
    for (command, entry) in [("/usage", "Usage"), ("/status", "Status")] {
        let mut stage = chat(filled(), SIZE);
        stage.write(command);
        stage.key(Key::Enter);
        stage.wait_for("Usage and status: api-refactor@desk");
        assert!(!stage.holds(command));
        stage.key(Key::Escape);
        stage.wait_until_gone("Usage and status: ");
        stage.act("More for api-refactor@desk", entry);
        stage.wait_for("Usage and status: api-refactor@desk");
        let sent = stage.seen().into_iter();
        let mut sent = sent.filter(|request| matches!(request, Request::Send { .. }));
        assert!(sent.next().is_none() && asked(&stage).is_empty());
    }
}

#[test]
fn a_new_conversation_says_what_is_lost_and_needs_a_yes() {
    let mut stage = chat(filled(), SIZE);
    stage.write("/clear look at the tasks");
    stage.key(Key::Enter);
    stage.wait_for("Begin a new conversation in api-refactor@desk?");
    shows(&stage, &["forgets this conversation", "It keeps its name"]);
    let sure = |stage: &Stage| {
        let all = asked(stage).into_iter();
        let all = all.filter_map(|ask| match ask {
            DriveAsk::Fresh { fresh, .. } if fresh.sure => Some(fresh),
            _ => None,
        });
        all.collect::<Vec<_>>()
    };
    assert!(sure(&stage).is_empty());
    assert!(stage.holds("/clear look at the tasks"));
    stage.click("Begin it");
    stage.wait_until_gone("Begin a new conversation in");
    let all = sure(&stage);
    let [fresh] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(fresh.words, "look at the tasks");
    assert_eq!(fresh.conversation, "ab12");
    assert!(!stage.holds("/clear"));
}

#[test]
fn the_menu_has_the_same_four() {
    let mut stage = chat(filled(), SIZE);
    stage.act("More for api-refactor@desk", "New conversation");
    stage.wait_for("Begin a new conversation in api-refactor@desk?");
    stage.key(Key::Escape);
    stage.wait_until_gone("Begin a new conversation in");
    stage.act("More for api-refactor@desk", "Compact");
    stage.settle();
    let all = asked(&stage);
    let is_compact =
        |ask: &DriveAsk| matches!(ask, DriveAsk::Run { run, .. } if run.command == "compact");
    assert_eq!(all.iter().filter(|ask| is_compact(ask)).count(), 1);
    let is_sure = |ask: &DriveAsk| matches!(ask, DriveAsk::Fresh { fresh, .. } if fresh.sure);
    assert!(!all.iter().any(is_sure));
}
