//! The texts that tell agents how to work: written by hand or with Claude, with
//! their versions, and proposals to and from others.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::kittest::{By, Queryable};
use murmur_core::Address;
use murmur_proto::{ContextAsk, ContextOf, ContextWay, Sender};
use support::{
    State, data, look, people,
    stage::Stage,
    starts::{self, texts},
};

const AGENT: &str = "api-refactor@desk";

fn stage(mut state: State, words: &[&str], size: (f32, f32)) -> Stage {
    for word in words {
        assert!(starts::play(word, &mut state.starting, &mut state.status));
    }
    Stage::new(Some(state), size)
}

fn wide(words: &[&str]) -> Stage {
    stage(data::busy(), words, (1280.0, 1_200.0))
}

fn asked(stage: &Stage) -> Vec<ContextAsk> {
    let is_change = |ask: &ContextAsk| {
        !matches!(
            ask,
            ContextAsk::Show { .. } | ContextAsk::AsRead { .. } | ContextAsk::Proposals
        )
    };
    let all = texts::asked(&stage.seen()).into_iter();
    all.filter(is_change).collect()
}

/// Waits until the editor has this text.
fn reads(stage: &mut Stage, text: &str) {
    stage.wait_for(" of 4000");
    assert!(stage.holds(text), "{text}");
}

/// The text for all agents, from the settings.
fn global(stage: &mut Stage) {
    stage.setting("Agents");
    stage.reach("Open the text");
    reads(stage, "Never push without a question.");
}

fn its_own(stage: &mut Stage, who: &str) {
    stage.about(who);
    stage.reach("Open the text for ");
    stage.settle();
}

#[test]
fn a_text_is_written_and_saved_over_the_one_that_was_seen() {
    let mut stage = wide(&[]);
    global(&mut stage);
    assert!(stage.shows("All of your agents read it, in all of your rooms."));
    assert!(stage.shows("Saved"));
    stage.reach("Text for all agents");
    stage.write(" Ask early.");
    stage.settle();
    assert!(stage.shows("Not saved"));
    assert!(stage.shows("agents hear it on the next turn."));
    // It is still there after another view.
    stage.view("Inbox");
    global(&mut stage);
    assert!(stage.shows("Not saved"));
    stage.click("Save");
    stage.wait_for("Saved. ");
    let all = asked(&stage);
    let [
        ContextAsk::Set {
            from,
            of,
            text,
            over,
        },
    ] = &all[..]
    else {
        panic!("{all:?}");
    };
    assert_eq!((from, of), (&Sender::User, &ContextOf::Global));
    assert!(text.contains(" Ask early."), "{text}");
    assert_eq!(over.as_deref(), Some("aa-9"));
}

/// What was done is said beside the text and the buttons, and never on them.
#[test]
fn a_note_covers_nothing_that_is_read_or_pressed() {
    for size in [(360.0, 780.0), (1280.0, 800.0)] {
        let mut stage = stage(data::busy(), &[], size);
        its_own(&mut stage, AGENT);
        reads(&mut stage, "You review Rust code.");
        stage.reach("Text for API refactor");
        stage.write(" Ask early.");
        stage.click("Save");
        stage.wait_for("Saved. ");
        look::wait_until_steady(&mut stage);
        covers_nothing(&stage, "Saved. ");
        // The line with "Undo" has the same place.
        stage.reach("Text for API refactor");
        stage.write(" Ask late.");
        stage.act("More for ", "Undo what is not saved");
        look::wait_until_steady(&mut stage);
        covers_nothing(&stage, "Your text is gone");
    }
}

fn covers_nothing(stage: &Stage, note: &str) {
    let window = &stage.window;
    let note = window.get_by_label_contains(note).rect();
    let field = By::new().role(Role::MultilineTextInput);
    let field = window.query_all(field).next().unwrap().rect();
    assert!(!note.intersects(field), "{note:?} {field:?}");
    for name in ["Heading", "List", "Code", "Save"] {
        let button = window.get_by_role_and_label(Role::Button, name).rect();
        assert!(!note.intersects(button), "{name}: {note:?} {button:?}");
    }
}

#[test]
fn two_texts_at_the_same_time_are_compared() {
    let mut stage = wide(&[]);
    global(&mut stage);
    stage.reach("Text for all agents");
    stage.write(" Ask early.");
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        let texts = state.starting.texts.as_mut().unwrap();
        texts.write(&ContextOf::Global, "Be quick.", "laptop");
    });
    stage.click("Save");
    stage.wait_for("saved another text on laptop meanwhile");
    assert!(stage.shows("Be quick."));
    stage.click("Keep mine");
    stage.wait_for("Saved. ");
    let all = asked(&stage);
    let Some(ContextAsk::Set { over, .. }) = all.last() else {
        panic!("{all:?}");
    };
    assert_eq!(over.as_deref(), Some("bb-1"));
}

#[test]
fn claude_proposes_and_the_human_saves() {
    let mut stage = wide(&[]);
    its_own(&mut stage, AGENT);
    reads(&mut stage, "You review Rust code.");
    stage.reach("What do you want the text to say?");
    stage.write("Answer in short sentences");
    stage.click("Ask Claude");
    stage.wait_for("I made it shorter and put your wish into a list.");
    let of: Address = AGENT.parse().unwrap();
    let all = asked(&stage);
    let [ContextAsk::Help(ask)] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(ask.of, ContextOf::Agent(of));
    assert!(ask.facts && !ask.folder && ask.turns.is_empty());
    assert!(stage.shows("new lines") && stage.shows("Never push."));
    // It is in view, so no note says it again.
    assert!(!stage.shows("Claude proposed a text"));
    stage.click("Use this text");
    stage.wait_for("Not saved");
    // Nothing was saved, and the text before is one step away.
    assert_eq!(asked(&stage).len(), 1);
    stage.click("Undo");
    stage.settle();
    assert!(!stage.shows("Not saved"));
}

#[test]
fn without_claude_the_reason_is_there() {
    let mut stage = wide(&["text no-claude"]);
    its_own(&mut stage, AGENT);
    reads(&mut stage, "You review Rust code.");
    stage.reach("What do you want the text to say?");
    stage.write("Shorter");
    stage.click("Ask Claude");
    stage.wait_for("none of your machines in this room can ask Claude now");
    assert!(stage.shows("install Claude Code here, or write the text yourself"));
}

#[test]
fn what_counts_is_in_one_picture() {
    let mut stage = wide(&[]);
    stage.about(AGENT);
    stage.click("What it reads");
    stage.wait_for("For all agents");
    for text in [
        "For this room",
        "For this agent",
        "open in the editor",
        "counts most",
    ] {
        assert!(stage.shows(text), "{text}");
    }
    stage.click("Read the text for all agents");
    assert!(stage.shows("Run the tests before you say that something works."));
    stage.click("Open the text for this room");
    reads(&mut stage, "Prices are in cents, never in floats.");
}

#[test]
fn an_older_version_comes_back() {
    let mut stage = wide(&[]);
    its_own(&mut stage, AGENT);
    reads(&mut stage, "You review Rust code.");
    stage.click("Versions");
    assert!(stage.shows("Counts now") && stage.shows("on laptop"));
    stage.click_on("on laptop · 28 characters");
    assert!(stage.shows("What going back would change:"));
    stage.click("Go back to this");
    stage.wait_for("The older text counts again.");
    let all = asked(&stage);
    let [ContextAsk::Back { version, .. }] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(version.as_deref(), Some("aa-3"));
}

#[test]
fn a_proposal_of_an_agent_waits_for_the_human() {
    let mut stage = wide(&["text proposal"]);
    its_own(&mut stage, AGENT);
    stage.wait_for("proposes a change");
    // The line for what waits has one too.
    look::nth(&mut stage, "Look at it", 1);
    // Words of others are only text.
    assert!(stage.shows("It finds <b>most</b> of what I would write anyway."));
    assert!(stage.shows("An agent wrote this. Say yes only if you want it yourself."));
    stage.click("Change it first");
    stage.reach("The whole text after your yes");
    stage.key(Key::End);
    stage.write(" Always.");
    stage.click("Accept it");
    stage.wait_for("The new text counts");
    let all = asked(&stage);
    let [ContextAsk::Accept { over, text, .. }] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(over, "aa-7");
    assert!(text.as_ref().unwrap().contains(" Always."));
}

#[test]
fn the_agent_of_somebody_else_gets_a_proposal_with_a_reason() {
    let state = people::shared();
    let mut stage = stage(state, &["text shown"], (1280.0, 1_600.0));
    its_own(&mut stage, "frontend@laptop");
    stage.wait_for("Only bob decides about this agent.");
    // They show it, so it is there to read, and there is nothing to save.
    assert!(stage.shows("You review Rust code.") && !stage.shows("Claude helps"));
    stage.reach("What to add at the end");
    stage.write("Answer me in English.");
    stage.reach("Why?");
    stage.write("I read no French.");
    stage.click("Send it to bob");
    stage.wait_for("Waits for bob");
    let all = asked(&stage);
    let [ContextAsk::Propose { way, text, why, .. }] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(*way, ContextWay::Add);
    assert_eq!(text, "Answer me in English.");
    assert_eq!(why, "I read no French.");
}

#[test]
fn removing_a_text_asks_first() {
    let mut stage = wide(&[]);
    global(&mut stage);
    stage.act("More for Text for all agents", "Remove the text");
    assert!(stage.shows("Remove the text for all agents?"));
    assert!(asked(&stage).is_empty());
    stage.click("Remove it");
    stage.wait_for("Saved. ");
    let all = asked(&stage);
    assert!(matches!(&all[..], [ContextAsk::Set { text, .. }] if text.is_empty()));
}

#[test]
fn a_narrow_window_has_the_text_and_its_help_behind_tabs() {
    let mut stage = stage(data::busy(), &[], (390.0, 844.0));
    its_own(&mut stage, AGENT);
    reads(&mut stage, "You review Rust code.");
    assert!(!stage.shows("What do you want the text to say?"));
    stage.click("Claude helps");
    assert!(stage.shows("What do you want the text to say?"));
    assert!(!stage.shows("Only this agent reads it."));
}
