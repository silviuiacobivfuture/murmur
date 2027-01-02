//! Starting agents, and writing to their subagents.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{
    Area, ControlAsk, DefaultsAsk, Request, StartAsk, StartStep, StartWindows, SubagentAsk,
    WishAnswer,
};
use support::{
    State, data, people,
    stage::Stage,
    starts::{self, subagents},
};

const AGENT: &str = "api-refactor@desk";

fn unlocked(mut state: State) -> State {
    state.pin = Some(starts::PIN.into());
    state.status.pin_set = true;
    state
}

fn stage(state: State) -> Stage {
    let mut stage = Stage::new(Some(unlocked(state)), (1280.0, 2_000.0));
    stage.view("Agents");
    stage
}

/// Types the PIN where the window asks for it.
fn unlock(stage: &mut Stage) {
    stage.write(starts::PIN);
    stage.key(Key::Enter);
    stage.settle();
}

fn asked(stage: &Stage) -> Vec<StartAsk> {
    let asked = |request| match request {
        Request::Start(ask) => Some(ask),
        _ => None,
    };
    stage.seen().into_iter().filter_map(asked).collect()
}

/// The form for this machine, after the PIN.
fn form(stage: &mut Stage) {
    stage.click("New agent");
    stage.click("Unlock");
    unlock(stage);
    stage.wait_for("Choose another folder");
}

#[test]
fn an_agent_starts_in_a_recent_folder() {
    let mut stage = stage(data::busy());
    stage.click("New agent");
    // What it means is there before the PIN.
    assert!(stage.shows("It has your rights on that computer"));
    stage.click("Unlock");
    unlock(&mut stage);
    stage.wait_for("Choose another folder");
    assert!(stage.holds("shop"));
    // Both ways are there at once, each with what it means.
    assert!(stage.shows("In a window") && stage.shows("In the background"));
    assert!(stage.shows("You can watch it and type to it on desk."));
    assert!(stage.shows("Claude starts in a window on desk, in ~/projects/shop."));
    stage.click("Start agent");
    stage.wait_for("Starting shop@desk");
    let all = asked(&stage);
    let Some(StartAsk::New { machine, agent }) = all.last() else {
        panic!("{all:?}");
    };
    assert_eq!(machine.as_str(), "desk");
    assert_eq!(agent.folder.as_deref(), Some("/home/dev/projects/shop"));
    assert_eq!(agent.name.as_ref().unwrap().as_str(), "shop");
    assert!(agent.window == Some(true) && !agent.create && !agent.lead);

    let step = |step, failure: Option<murmur_proto::Failure>| {
        move |state: &mut State| {
            let mut info = starts::info("s1", "shop", step);
            info.failure = failure;
            starts::put(&mut state.status, "desk", info);
        }
    };
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(step(StartStep::Opened, Some(starts::not_signed_in())));
    stage.wait_for("shop@desk did not start");
    assert!(stage.shows("Fix: sign in there, then try again"));
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(step(StartStep::Joined, None));
    stage.wait_for("shop@desk is in the room");
}

#[test]
fn a_new_folder_is_made() {
    let mut stage = stage(data::busy());
    form(&mut stage);
    stage.click("Choose another folder");
    stage.wait_for("projects");
    stage.click("projects");
    stage.wait_for("coffee-site");
    stage.reach("Make a new folder in it");
    stage.write("bakery");
    stage.click("Make and use it");
    stage.wait_for("murmur makes it");
    stage.click("Start agent");
    stage.wait_for("Starting bakery@desk");
    let all = asked(&stage);
    let Some(StartAsk::New { agent, .. }) = all.last() else {
        panic!("{all:?}");
    };
    assert_eq!(agent.folder.as_deref(), Some("/home/dev/projects/bakery"));
    assert!(agent.create);
}

#[test]
fn a_machine_is_opened_with_one_yes_and_the_sheet_goes_on() {
    let mut state = data::busy();
    state.starting.password = true;
    state.starting.allowed.clear();
    state.starting.is_silent = true;
    let mut stage = stage(state);
    stage.click("New agent");
    stage.click("Unlock");
    unlock(&mut stage);
    stage.wait_for("desk does not start agents yet");
    stage.click("Allow it");
    stage.wait_for("Allow your other machines to work on desk?");
    // What the sheet needs is chosen, and more can be.
    stage.click("Change its settings");
    stage.click("Allow");
    stage.wait_for("Another machine wants it");
    stage.reach("Murmur password");
    stage.write("secret of the room");
    stage.click("Allow");
    // Back in the sheet, which looks again.
    stage.wait_for("Choose another folder");
    let permits = |request| match request {
        Request::Control(ControlAsk::Permit {
            parts, password, ..
        }) => Some((parts, password.is_some())),
        _ => None,
    };
    let all: Vec<_> = stage.seen().into_iter().filter_map(permits).collect();
    let parts = vec![Area::Starts, Area::Control];
    assert_eq!(all, [(parts.clone(), false), (parts, true)]);
}

/// What was sent for a yes, and each start, in their order.
fn yes_and_starts(stage: &Stage) -> Vec<String> {
    let said = |request| match request {
        Request::Control(ControlAsk::Permit {
            folders, password, ..
        }) => {
            let list = folders.map_or_else(Vec::new, |folders| folders.list);
            Some(format!("yes {} {}", list.join(","), password.is_some()))
        }
        Request::Start(StartAsk::New { agent, .. }) => {
            Some(format!("new {}", agent.folder.unwrap_or_default()))
        }
        _ => None,
    };
    stage.seen().into_iter().filter_map(said).collect()
}

#[test]
fn the_folder_comes_first_and_one_press_allows_it_and_starts() {
    let mut state = data::busy();
    state.starting.password = true;
    state.starting.allowed.clear();
    let mut stage = stage(state);
    form(&mut stage);
    // What a yes opens is there before the button.
    assert!(stage.shows("Allow starts on desk?"));
    assert!(stage.shows("has your rights on that computer"));
    assert!(!stage.shows("Start agent"));
    stage.press_line("notes, ");
    stage.wait_for("Agents can start in /home/dev/notes, in everything inside");
    assert!(yes_and_starts(&stage).is_empty());
    stage.click("Allow and start");
    stage.wait_for("wants the password of the room");
    stage.reach("Murmur password");
    stage.write("secret of the room");
    stage.click("Allow and start");
    stage.wait_for("Starting notes@desk");
    assert_eq!(
        yes_and_starts(&stage),
        [
            "yes /home/dev/notes false",
            "yes /home/dev/notes true",
            "new /home/dev/notes"
        ]
    );
}

#[test]
fn a_folder_that_is_not_allowed_says_what_the_yes_adds() {
    let mut stage = stage(data::busy());
    form(&mut stage);
    stage.press_line("notes, ");
    stage.wait_for("Allow this folder?");
    assert!(stage.shows("Agents can also start in /home/dev/notes"));
    // Another one that is allowed needs no yes.
    stage.press_line("shop, ");
    stage.wait_for("Start agent");
    assert!(!stage.shows("Allow this folder?"));
    stage.click("Start agent");
    stage.wait_for("Starting shop@desk");
    assert_eq!(yes_and_starts(&stage), ["new /home/dev/projects/shop"]);
}

#[test]
fn sessions_of_another_machine_join_the_room() {
    let mut stage = stage(data::busy());
    stage.ctrl(Key::K);
    stage.write("Add agents");
    stage.key(Key::Enter);
    unlock(&mut stage);
    stage.wait_for("It does not show its sessions to your other machines yet.");
    stage.click("Allow it on laptop");
    stage.wait_for("Allow your other machines to work on laptop?");
    stage.reach("Murmur password");
    stage.write("secret of the room");
    stage.click("Allow");
    stage.wait_for("Price list");
    stage.reach("Price list, not taken");
    stage.click("Add 1 agent");
    stage.wait_for("Added Price list");
    let is_there = |request: &Request| {
        matches!(request, Request::Control(ControlAsk::Do { machine, change, .. })
            if machine.as_str() == "laptop" && matches!(**change, Request::EnableAgent { .. }))
    };
    assert!(stage.seen().iter().any(is_there));
}

#[test]
fn a_folder_that_is_gone_can_be_chosen_again() {
    let mut state = data::busy();
    state.starting.refuse = Some(starts::no_folder());
    let mut stage = stage(state);
    form(&mut stage);
    stage.click("Start agent");
    stage.wait_for("is not there");
    assert!(stage.shows("Allow this folder"));
    // What was typed is still there.
    assert!(stage.holds("shop"));
}

#[test]
fn another_human_is_asked_for_an_agent() {
    let mut state = people::shared();
    state.status.lead = None;
    let theirs = state.status.machines.iter().find(|one| one.is_foreign);
    let theirs = theirs.unwrap().name.to_string();
    let mut stage = stage(state);
    stage.click("New agent");
    stage.pick("Machine: ", &theirs);
    stage.wait_for("What is it for?");
    stage.reach("What is it for?");
    stage.write("The texts need a French version");
    stage.click_on("Ask ");
    stage.wait_for("only if they say yes");
    let all = asked(&stage);
    assert!(matches!(all.last(), Some(StartAsk::Wish { why, .. }) if why.contains("French")));

    // The sheet is still open when the answer comes.
    stage.daemon.as_ref().unwrap().change(|state| {
        starts::asked(&mut state.status);
        for one in &mut state.status.machines {
            let starts = one.facts.as_mut().and_then(|facts| facts.starts.as_mut());
            if let Some(asked) = starts.and_then(|starts| starts.asked_for.first_mut()) {
                asked.answer = Some(WishAnswer::No);
            }
        }
    });
    stage.wait_for(" said no");
    assert!(stage.shows("You can ask again."));
    assert!(!stage.shows("only if they say yes"));
}

#[test]
fn the_answers_of_others_are_in_the_list() {
    let mut state = people::shared();
    starts::asked(&mut state.status);
    let stage = stage(state);
    for said in [" for an agent", " said yes", " said no", "Name: tests"] {
        assert!(stage.shows(said), "{said}");
    }
    // Nobody can answer one's own question.
    assert!(!stage.shows("Choose where"));
}

#[test]
fn a_wish_of_somebody_waits_and_is_answered() {
    let mut state = data::busy();
    starts::wish(&mut state.status, "desk");
    let mut stage = Stage::new(Some(unlocked(state)), (1280.0, 2_000.0));
    stage.view("Inbox");
    assert!(stage.shows("asks for an agent"));
    stage.view("Agents");
    // It is shown as text.
    assert!(stage.shows("<b>Today</b>"));
    stage.click("Say no");
    unlock(&mut stage);
    stage.wait_for("You said no to Ann");
    let all = asked(&stage);
    assert!(matches!(
        all.last(),
        Some(StartAsk::Answer { agent: None, .. })
    ));
}

#[test]
fn an_agent_that_murmur_started_is_shown_and_stopped() {
    let mut state = data::busy();
    starts::started(&mut state.status, "desk", "api-refactor", false);
    let mut stage = stage(state);
    stage.about(AGENT);
    stage.click("Show its window");
    unlock(&mut stage);
    stage.wait_for("Opening the window of");
    stage.click("Stop");
    stage.wait_for("What it does now is interrupted.");
    stage.click("Stop it");
    stage.wait_for("Stopped api-refactor@desk");
    let all = asked(&stage);
    assert!(matches!(all[all.len() - 1], StartAsk::Stop { .. }));
}

#[test]
fn a_subagent_is_told_something() {
    let mut state = data::busy();
    subagents::subagents(&mut state.status, "desk", "api-refactor");
    let told = subagents::told(&state.status, "desk", "api-refactor");
    state.history.splice(0..0, told.into_iter().rev());
    let mut stage = stage(state);
    stage.open_work(AGENT);
    stage.click("Unlock");
    unlock(&mut stage);
    stage.click("Subagents 2");
    assert!(stage.shows("Find where the login is checked"));
    assert!(stage.shows("Stopped by an error"));
    stage.click_on("Find where the login is checked, ");
    stage.wait_for("Waits for its next tool use");
    stage.click("Write to this subagent");
    stage.write("Look at the tests too.");
    stage.press(Modifiers::NONE, Key::Enter);
    stage.wait_for("Sent to the subagent");
    assert!(!stage.holds("Look at the tests too."));
    let tell = |request: &Request| match request {
        Request::Subagents(SubagentAsk::Tell {
            subagent, through, ..
        }) => Some((subagent.clone(), *through)),
        _ => None,
    };
    let all: Vec<_> = stage.seen().iter().filter_map(tell).collect();
    assert_eq!(all, [("a1".to_owned(), false)]);

    // One that ended is reached through its agent.
    stage.click("Back");
    stage.click_on("Plan the new basket, ");
    stage.wait_for("It ended before this arrived");
    stage.click_on("Send through ");
    stage.settle();
    let all: Vec<_> = stage.seen().iter().filter_map(tell).collect();
    assert_eq!(all.last(), Some(&("e3".to_owned(), true)));
}

fn windows(stage: &Stage) -> Vec<(Option<bool>, bool)> {
    let seen = stage.seen().into_iter();
    seen.filter_map(|one| match one {
        Request::Defaults(DefaultsAsk::Windows { shown, everywhere }) => Some((shown, everywhere)),
        _ => None,
    })
    .collect()
}

#[test]
fn the_settings_say_if_new_agents_get_a_window() {
    let mut stage = stage(data::busy());
    stage.setting("Agents");
    assert!(stage.shows("On desk, a window opens. You can watch the agent and type to it."));
    stage.reach("Show a terminal window for new agents");
    stage.settle();
    assert_eq!(windows(&stage), [(Some(false), true)]);
}

#[test]
fn what_cannot_be_done_on_a_machine_stands_at_the_choice() {
    let mut state = data::busy();
    state.status.start_windows = StartWindows {
        all: false,
        own: Some(true),
        no_window: true,
        ..StartWindows::default()
    };
    let mut stage = stage(state);
    stage.setting("Agents");
    assert!(stage.shows("desk has a choice of its own. You change it on its page."));
    assert!(stage.shows("No window can open on desk now."));
}
