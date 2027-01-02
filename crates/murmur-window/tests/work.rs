//! What an agent did, as the window shows it. All transcripts are invented.
// The stand-in for the daemon needs a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::{By, Queryable};
use murmur_proto::{Actor, AgentStatus, At, Request};
use support::{
    data,
    people::{HOME, OFFICE, shared},
    reading::{add, asked, kept, opened, text, top, with},
    stage::Stage,
    talks,
    work::{self, Line, Work, said, used},
};

const SIZE: (f32, f32) = (1120.0, 740.0);
const AGENT: &str = "api-refactor@desk";

#[test]
fn steps_are_one_closed_line_and_text_stays_text() {
    let hostile = "<img src=x onerror=alert(1)> [run](javascript:alert(1))\u{202e}";
    let mut lines = vec![said(Actor::Human, "", hostile)];
    for (n, file) in ["a", "b", "c", "d", "a"].iter().enumerate() {
        let input = format!("file_path: src/{file}.rs");
        lines.extend(used(&format!("r{n}"), "Read", &input, "fine"));
    }
    lines.extend(used("b1", "Bash", "command: cargo test", "SECRET OUTPUT"));
    let mut bad = used("b2", "Bash", "command: cargo clippy", "bad");
    bad[1].failed = true;
    lines.extend(bad);
    let mut stage = opened(with(lines));
    assert!(stage.shows("Read 4 files, ran 2 commands, 1 failed"));
    assert!(stage.shows("<img src=x onerror=alert(1)> [run](javascript:alert(1))"));
    assert!(!stage.shows("\u{202e}"));
    assert!(!stage.shows("SECRET OUTPUT"));
    stage.press_line("Read 4 files");
    assert!(stage.shows("Ran cargo clippy, Failed"));
    assert!(!stage.shows("SECRET OUTPUT"));
    stage.press_line("Ran cargo test");
    assert!(stage.shows("SECRET OUTPUT") && stage.shows("Input for Bash"));
}

#[test]
fn it_waits_for_news_while_nothing_else_waits() {
    let mut stage = opened(with(vec![text(1)]));
    std::thread::sleep(Duration::from_millis(350));
    stage.settle();
    let last = asked(&stage).pop().unwrap();
    assert!(matches!(last.at, At::After(_)));
    assert_eq!(last.wait_ms, murmur_proto::WORK_WAIT_MILLIS);

    // The request is still waiting. A message goes out at once all the same.
    let start = Instant::now();
    stage.ctrl(Key::N);
    stage.write("reviewer@desk");
    stage.key(Key::Enter);
    stage.write("Hello");
    stage.key(Key::Enter);
    let is_send = |request: &Request| matches!(request, Request::Send { .. });
    while !stage.seen().iter().any(is_send) {
        assert!(start.elapsed() < Duration::from_secs(5));
        stage.settle();
    }

    // The view was left with that, so nothing more is asked about this agent. The chat that
    // is open now asks about its own. What was asked just before can be on its way.
    let about_it = |stage: &Stage| {
        let all = asked(stage).into_iter();
        all.filter(|ask| ask.agent.to_string() == AGENT).count()
    };
    std::thread::sleep(Duration::from_millis(500));
    stage.settle();
    let count = about_it(&stage);
    add(&stage, vec![text(2)]);
    std::thread::sleep(Duration::from_millis(500));
    stage.settle();
    assert_eq!(about_it(&stage), count);
    stage.open_work(AGENT);
    stage.wait_for("Answer number 2.");
}

#[test]
fn what_is_open_stays_open_when_there_is_more() {
    let mut stage = opened(with(used("a", "Bash", "command: ls", "listed").into()));
    stage.press_line("Ran ls");
    assert!(stage.shows("listed"));
    add(&stage, used("b", "Bash", "command: pwd", "here").into());
    stage.wait_for("Ran 2 commands");
    add(&stage, vec![text(3)]);
    stage.wait_for("Answer number 3.");
    stage.press_line("Ran 2 commands");
    assert!(stage.shows("Ran pwd") && stage.shows("listed"));
    add(&stage, used("c", "Bash", "command: id", "me").into());
    stage.wait_for("Ran id");
    assert!(stage.shows("listed"));
}

#[test]
fn secrets_are_hidden_until_they_are_asked_for() {
    let mut own = said(Actor::Human, "", "my token abc");
    own.sensitive = true;
    let mut step = used("s", "Bash", "command: export T=abc", "T=abc");
    step.iter_mut().for_each(|line| line.sensitive = true);
    let mut stage = opened(with([vec![own], step.into()].concat()));
    stage.press_line("Ran a command");
    assert!(!stage.shows("abc"));
    stage.click("Show");
    assert!(stage.shows("my token abc") && !stage.shows("export T"));
}

fn task(subagent: Option<&str>) -> Vec<Line> {
    let input = "description: Look\nsubagent_type: Explore";
    let mut lines = used("self", "Agent", input, "Found it");
    lines[0].subagent = subagent.map(Into::into);
    lines.into()
}

#[test]
fn a_subagent_that_names_itself_does_not_go_round_in_circles() {
    let mut state = with(task(Some("x1")));
    let mut own = Work::default();
    work::more(&mut own, task(Some("x1")));
    let lines = own.transcripts.remove(&None).unwrap();
    state.work.transcripts.insert(Some("x1".into()), lines);
    let mut stage = opened(state);
    stage.press_line("Subagent Explore");
    stage.settle();
    let line = By::new().predicate(|node| {
        let label = node.label().unwrap_or_default();
        node.role() == Role::Button && label.starts_with("Subagent Explore")
    });
    let inner = stage.window.query_all(line);
    assert_eq!(inner.count(), 2);
    assert!(asked(&stage).iter().any(|ask| ask.subagent.is_some()));
}

#[test]
fn a_subagent_can_be_looked_for_again() {
    let mut stage = opened(with(task(None)));
    stage.press_line("Subagent Explore");
    assert!(stage.shows("Its steps were not found."));
    stage.daemon.as_ref().unwrap().change(|state| {
        let mut other = Work::default();
        work::more(&mut other, vec![said(Actor::Agent, "", "Do look")]);
        let lines = other.transcripts.remove(&None).unwrap();
        let known = &mut state.work.transcripts;
        known.insert(Some("y2".into()), lines);
        known.get_mut(&None).unwrap()[0].subagent = Some("y2".into());
    });
    stage.click("Look again");
    stage.wait_for("Do look");
    assert!(stage.shows("Its task"));
}

#[test]
fn long_texts_come_in_parts_and_a_picture_is_only_named() {
    let long = format!("{}THE END", "word ".repeat(6_000));
    let mut shot = used("p", "Shot", "", "");
    shot[1].name = "image/png".into();
    shot[1].size = 5_000;
    let lines = [vec![said(Actor::Agent, "", &long)], shot.into()].concat();
    let mut stage = opened(with(lines));
    stage.press_line("Used Shot");
    stage.scroll(2_000.0);
    assert!(stage.shows("image/png, 5.0 kB"));
    assert!(!stage.shows("THE END"));
    for _ in 0..2 {
        stage.press_line("Show more of");
        // It grew below its button, which moved down.
        stage.scroll(20_000.0);
    }
    assert!(!stage.shows("Show more of"));
    let is_block = |request: &&Request| matches!(request, Request::Block(_));
    assert!(stage.seen().iter().filter(is_block).count() == 2);
    stage.wait_for("THE END");
}

#[test]
fn what_stands_in_the_way_is_said_and_not_asked_again_and_again() {
    let cases = [
        ("work.pin_needed", "Set a PIN"),
        ("work.outdated", "murmur on laptop is too old for this"),
        ("work.missing", "It appears after the current turn"),
        ("work.away", "laptop cannot be reached"),
    ];
    for (code, says) in cases {
        let mut state = with(vec![said(Actor::Agent, "", "Back")]);
        state.work.refuse = Some(work::refusal(code, "no"));
        let mut stage = Stage::new(Some(state), SIZE);
        stage.open_work("frontend@laptop");
        stage.settle();
        stage.settle();
        assert!(stage.shows(says), "{code}");
        assert_eq!(asked(&stage).len(), 1, "{code}");
        // Once something about the agent changes, it is worth another try.
        stage.daemon.as_ref().unwrap().change(|state| {
            state.work.refuse = None;
            let agents = state.status.machines.iter_mut().flat_map(|m| &mut m.agents);
            for agent in agents.filter(|agent| agent.name.as_str() == "frontend") {
                agent.status = match agent.status {
                    AgentStatus::Idle => AgentStatus::Working,
                    _ => AgentStatus::Idle,
                };
            }
        });
        stage.wait_for("Back");
    }
}

#[test]
fn a_pin_is_needed_and_everything_is_forgotten_once_locked() {
    let mut state = with(vec![said(Actor::Human, "", "private")]);
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = opened(state);
    assert!(stage.shows("What an agent did can hold secrets, so it needs your PIN."));
    assert!(asked(&stage).is_empty());
    stage.click("Unlock");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("private");
    // On a connection that is kept, a wait is short.
    std::thread::sleep(Duration::from_millis(400));
    stage.settle();
    let longest = asked(&stage).iter().map(|ask| ask.wait_ms).max();
    assert!(longest.is_some_and(|wait| 0 < wait && wait <= 2_000));
    add(&stage, vec![text(1)]);
    stage.wait_for("Answer number 1.");

    assert!(kept(&stage) > 0);
    stage.ctrl(Key::L);
    stage.wait_for("it needs your PIN");
    assert!(!stage.shows("private"));
    assert_eq!(kept(&stage), 0);
    // Not even what was still on its way comes back.
    let count = asked(&stage).len();
    add(&stage, vec![text(2)]);
    std::thread::sleep(Duration::from_millis(2_500));
    stage.settle();
    assert_eq!((kept(&stage), asked(&stage).len()), (0, count));
}

#[test]
fn nothing_is_kept_once_this_machine_has_left_the_room() {
    let mut stage = opened(with(vec![text(1)]));
    assert!(kept(&stage) > 0);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| state.status.room = None);
    stage.settle();
    assert_eq!(kept(&stage), 0);
}

#[test]
fn a_foreign_agent_is_never_asked_for_its_work() {
    let mut state = with(vec![text(1)]);
    let laptop = state
        .status
        .machines
        .iter_mut()
        .find(|m| m.name.as_str() == "laptop");
    let laptop = laptop.unwrap();
    (laptop.is_foreign, laptop.human) = (true, Some("ann".parse().unwrap()));
    let mut stage = Stage::new(Some(state), SIZE);
    stage.open_work("frontend@laptop");
    stage.click("Work");
    stage.settle();
    assert!(stage.shows("Only ann can read this"));
    assert!(asked(&stage).is_empty());
}

#[test]
fn messages_and_prompts_are_one_list_in_order() {
    let mut state = with(vec![]);
    state.history = talks::talks();
    let task = "Check that every handler in routes.rs returns the documented error codes.";
    let mut stage = Stage::new(
        Some({
            // The first is also a message, the other was typed in the terminal.
            let prompts = [task, "Typed here"].map(|text| said(Actor::Human, "", text));
            work::more(&mut state.work, prompts.into());
            let own = state.work.transcripts.get_mut(&None).unwrap();
            own[0].at = Some(data::now() - 40 * data::MINUTE);
            own[1].at = Some(data::now() - 4 * data::MINUTE);
            state
        }),
        (1120.0, 1400.0),
    );
    stage.open_work(AGENT);
    stage.click("With others");
    stage.wait_for("Typed here");
    assert_eq!(stage.window.query_all_by_label_contains(task).count(), 1);
    let answer = top(&stage, "All 31 codes");
    let typed = top(&stage, "Typed here");
    let question = top(&stage, "Should I also remove");
    assert!(answer < typed && typed < question);
    assert!(stage.shows("asks you") && stage.shows("in the terminal"));
    // The navigation has a button with this name as well.
    let agents = stage
        .window
        .get_by_role_and_label(Role::RadioButton, "Agents");
    agents.click();
    stage.settle();
    assert!(!stage.shows("Typed here") && stage.shows("Please tell us before"));
    stage.click("Human");
    stage.settle();
    assert!(stage.shows("Typed here") && !stage.shows("Please tell us before"));
}

#[test]
fn another_room_gets_nothing_of_it() {
    let mut state = shared();
    state.work = with(vec![said(Actor::Human, "", "private")]).work;
    let mut stage = opened(state);
    assert!(stage.shows("private"));
    stage.click("Choose a room, 1 waiting in others");
    let role = Role::MenuItemRadio;
    stage.window.get_by_role_and_label(role, "office").click();
    stage.settle();
    assert_eq!(kept(&stage), 0);
    stage.wait_for("of ann, not yours");
    assert!(!stage.shows("private"));
    let daemon = stage.daemon.as_ref().unwrap();
    let mut state = daemon.state.lock().unwrap();
    let seen = |state: &mut support::State, id: &str| {
        let seen = &state.at(&Some(id.into())).seen;
        let is_work = |request: &&Request| matches!(request, Request::Work(_));
        seen.iter().filter(is_work).count()
    };
    assert_eq!(seen(&mut state, OFFICE), 0);
    assert!(seen(&mut state, HOME) > 0);
}

#[test]
fn it_follows_an_agent_to_its_new_name() {
    let mut stage = opened(with(vec![text(1)]));
    stage.daemon.as_ref().unwrap().change(|state| {
        let agents = &mut state.status.machines[0].agents;
        let agent = agents
            .iter_mut()
            .find(|a| a.name.as_str() == "api-refactor");
        let agent = agent.unwrap();
        agent.name = "release-notes".parse().unwrap();
        agent.title = "Release notes".into();
    });
    stage.wait_for("Write to Release notes");
    assert!(stage.shows("Answer number 1."));
    add(&stage, vec![text(2)]);
    stage.wait_for("Answer number 2.");
    add(&stage, vec![text(3)]);
    stage.wait_for("Answer number 3.");
    let last = asked(&stage).pop().unwrap();
    assert_eq!(last.agent.to_string(), "release-notes@desk");
}
