//! The list of chats: what each line tells, its menu, and agents that were removed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{
    DroppedFile, Event, Key, Modifiers, PointerButton, Pos2, Rect, accesskit::Role, pos2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::{Delivery, Request};
use support::{
    crowd, data, gone,
    look::{hides, shows},
    managed,
    stage::{COPIED, Stage},
};

const WIDE: (f32, f32) = (1280.0, 1_100.0);
const NARROW: (f32, f32) = (360.0, 1_200.0);
const REVIEWER: &str = "Code reviewer, reviewer@desk";
const A1: &str = "a1-lp, a1-lp@desk";
const REASON: &str = "a1-lp was removed from this room. You can read the chat, but you cannot \
                      write to it.";

#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("the window never reads a dropped file".into())
    }
}

fn chats(size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(gone::room()), size);
    stage.view("Chats");
    stage.settle();
    stage
}

fn removed(size: (f32, f32)) -> Stage {
    let mut stage = chats(size);
    stage.reach(gone::LINE);
    stage.reach(A1);
    stage
}

fn at(stage: &Stage, name: &str) -> Rect {
    let mut all = stage.window.get_all_by_label_contains(name);
    all.next().unwrap().rect()
}

fn right_click(stage: &mut Stage, pos: Pos2) {
    stage.window.hover_at(pos);
    for pressed in [true, false] {
        stage.window.event(Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        stage.window.step();
    }
    stage.settle();
}

/// The entries of the open menu, from the top.
fn menu(stage: &Stage) -> Vec<String> {
    let all = stage.window.query_all_by_role(Role::MenuItem);
    all.map(|node| node.accesskit_node().label().unwrap())
        .collect()
}

fn is_sent(stage: &Stage) -> bool {
    let all = stage.seen();
    all.iter().any(|one| matches!(one, Request::Send { .. }))
}

#[test]
fn a_line_tells_where_an_agent_is_and_what_it_does() {
    let stage = chats(WIDE);
    shows(
        &stage,
        &[
            "desk, home, Reviewer, WEB",
            "Ready",
            "Offline since",
            "laptop, home",
            "@all, 6 agents",
        ],
    );
    hides(&stage, &["No messages yet"]);
    // `frontend` waits until the Human lets its message pass.
    shows(&stage, &["Waiting for you"]);
}

#[test]
fn removed_agents_are_small_and_below_their_line() {
    let mut stage = chats(WIDE);
    hides(&stage, &[A1]);
    let line = at(&stage, gone::LINE);
    stage.click(gone::LINE);
    shows(&stage, &[A1, "old-docs, old-docs@laptop"]);
    hides(&stage, &["Close the list", "Write the page for the offer"]);
    let (first, normal) = (at(&stage, A1), at(&stage, REVIEWER));
    assert!(first.top() >= line.bottom() && first.left() > line.left() + 20.0);
    assert!(first.height() < normal.height() / 2.0);
    stage.click(gone::LINE);
    hides(&stage, &[A1]);
}

#[test]
fn nothing_can_be_written_to_a_removed_agent() {
    for size in [WIDE, NARROW] {
        let mut stage = removed(size);
        shows(
            &stage,
            &[
                REASON,
                "A new agent can go on with its work.",
                "Start a new agent",
                "Removed",
            ],
        );
        hides(
            &stage,
            &[
                "Write to a1-lp",
                "Attach files",
                "Let agents work",
                "Not enabled now",
            ],
        );
        let fields = stage.window.query_all_by_role(Role::MultilineTextInput);
        assert_eq!(fields.count(), 0);
        // The whole reason is in the window.
        let window = stage.window.ctx.content_rect();
        assert!(window.contains_rect(at(&stage, REASON)), "{size:?}");
        stage.write("hello?");
        stage.key(Key::Enter);
        stage.press(Modifiers::ALT, Key::O);
        hides(&stage, &["Choose files"]);
        stage.key(Key::R);
        stage.key(Key::E);
        assert!(!is_sent(&stage));
        hides(&stage, &["Reply to:", "Change your message"]);
    }
}

#[test]
fn a_draft_for_an_agent_that_is_removed_can_be_copied() {
    let mut stage = Stage::new(Some(data::busy()), WIDE);
    stage.view("Chats");
    stage.reach(REVIEWER);
    stage.click("Write to Code reviewer on desk");
    stage.write("Half a thought");
    stage.daemon.as_ref().unwrap().change(|state| {
        let agents = &mut state.status.machines[0].agents;
        agents.retain(|one| one.name.as_str() != "reviewer");
    });
    stage.wait_for("was removed from this room");
    stage.reach("Copy the text");
    let wishes = stage.wishes.lock().unwrap();
    assert_eq!(wishes.copied, ["Half a thought"]);
    drop(wishes);
    shows(&stage, &["Copy the text"]);
}

#[test]
fn a_message_says_if_the_removal_ended_it_and_cannot_be_sent_again() {
    let mut stage = removed(WIDE);
    shows(
        &stage,
        &[
            "The agent was removed before it got this.",
            // The other one was denied first.
            "Denied, or blocked by the agent's receive policy",
        ],
    );
    hides(&stage, &["Send again", "Edit"]);
    stage.reach("old-docs, old-docs@laptop");
    // Its removal is known, but not when the message ended.
    shows(&stage, &["Denied, or blocked"]);
    hides(&stage, &["The agent was removed before it got this."]);
}

#[test]
fn an_offline_agent_can_be_written_to_and_waits() {
    let mut stage = chats(WIDE);
    stage.reach("docs, docs@desk");
    stage.click("Write to docs on desk");
    stage.write("When you are back");
    stage.key(Key::Enter);
    assert!(is_sent(&stage));
}

#[test]
fn files_dropped_on_a_removed_agent_go_nowhere() {
    COPIED.lock().unwrap().clear();
    let mut stage = removed(WIDE);
    let file = stage.folder.path().join("notes.txt");
    std::fs::write(&file, "x").unwrap();
    let dropped = std::sync::Arc::new(Dropped(file));
    stage.window.input_mut().dropped_files = vec![dropped];
    stage.window.step();
    stage.window.input_mut().dropped_files.clear();
    stage.settle();
    shows(&stage, &[REASON]);
    hides(&stage, &["notes.txt"]);
}

#[test]
fn a_dropped_folder_is_refused_at_once() {
    let mut stage = chats(WIDE);
    let folder = stage.folder.path().join("pictures");
    std::fs::create_dir(&folder).unwrap();
    stage.window.input_mut().dropped_files = vec![std::sync::Arc::new(Dropped(folder))];
    stage.window.step();
    stage.window.input_mut().dropped_files.clear();
    stage.settle();
    shows(&stage, &["The folder was not attached"]);
}

#[test]
fn the_right_click_and_the_three_dots_show_the_same_entries() {
    for (name, with) in [
        (REVIEWER, "reviewer@desk"),
        (A1, "a1-lp@desk"),
        ("API refactor, api-refactor@desk", "api-refactor@desk"),
    ] {
        let mut stage = chats(WIDE);
        stage.reach(gone::LINE);
        let pos = at(&stage, name).center();
        right_click(&mut stage, pos);
        let pointer = menu(&stage);
        let all = [
            "Open the chat",
            "See its work",
            "Open its settings",
            "Copy its address",
        ];
        // One that was removed has neither work nor settings here.
        let first = if name == A1 {
            vec![all[0], all[3]]
        } else {
            all.to_vec()
        };
        assert_eq!(pointer[..first.len()], first);
        stage.key(Key::Escape);
        assert!(menu(&stage).is_empty());
        stage.reach(name);
        stage.reach(&format!("More for {with}"));
        assert_eq!(menu(&stage), pointer, "{with}");
    }
}

#[test]
fn a_removed_agent_and_everybody_have_only_what_works() {
    let mut stage = chats(WIDE);
    stage.reach(gone::LINE);
    let pos = at(&stage, A1).center();
    right_click(&mut stage, pos);
    let only = ["Open the chat", "Copy its address", "Hide chat"];
    assert_eq!(menu(&stage), only);
    stage.key(Key::Escape);
    let pos = at(&stage, "Whole room: home, @all").center();
    right_click(&mut stage, pos);
    assert_eq!(menu(&stage), ["Open the chat", "Copy its address"]);
}

#[test]
fn a_right_click_selects_and_sends_nothing() {
    let mut stage = chats(WIDE);
    let seen = stage.seen().len();
    shows(&stage, &["Write to"]);
    let open = stage.names("Write to");
    let pos = at(&stage, REVIEWER).center();
    right_click(&mut stage, pos);
    assert_eq!(stage.names("Write to"), open);
    assert_eq!(stage.seen().len(), seen);
    stage
        .window
        .get_by_role_and_label(Role::MenuItem, "Copy its address")
        .click();
    stage.settle();
    assert_eq!(stage.wishes.lock().unwrap().copied, ["reviewer@desk"]);
    // Below the list is nothing to do.
    right_click(&mut stage, pos2(400.0, 1_080.0));
    assert!(menu(&stage).is_empty());
}

#[test]
fn the_menu_opens_with_the_keys_too_and_gives_the_focus_back() {
    for (modifiers, key) in [(Modifiers::NONE, Key::Menu), (Modifiers::SHIFT, Key::F10)] {
        let mut stage = chats(WIDE);
        stage.reach(REVIEWER);
        stage.key(Key::Escape);
        let row = stage
            .window
            .get_all_by_label_contains(REVIEWER)
            .next()
            .unwrap();
        row.focus();
        stage.settle();
        stage.press(modifiers, key);
        assert_eq!(menu(&stage)[..2], ["Open the chat", "See its work"]);
        stage.key(Key::Escape);
        assert!(menu(&stage).is_empty());
        stage.press(modifiers, key);
        for _ in 0..3 {
            stage.key(Key::ArrowDown);
        }
        stage.key(Key::Enter);
        assert_eq!(stage.wishes.lock().unwrap().copied, ["reviewer@desk"]);
    }
}

#[test]
fn agents_in_rooms_and_in_agents_have_the_same_menu() {
    let mut state = data::busy();
    managed::managed(&mut state.status);
    crowd::rooms(&mut state.status, 3);
    let mut stage = Stage::new(Some(state), (1280.0, 2_400.0));
    let mut all = Vec::new();
    for view in ["Agents", "Rooms"] {
        stage.view(view);
        stage.settle();
        let pos = at(&stage, REVIEWER).center();
        right_click(&mut stage, pos);
        all.push(menu(&stage));
        stage.key(Key::Escape);
    }
    assert_eq!(
        all[0][..3],
        ["Open the chat", "See its work", "Open its settings"]
    );
    assert!(all[0].contains(&"Move to a room".to_owned()));
    assert_eq!(all[0], all[1]);
}

/// Whatever the names are, the machine and the room are there in full for a tooltip and
/// for screen readers, and nothing leaves the list.
#[test]
fn long_names_stay_in_a_narrow_list() {
    for size in [(760.0, 900.0), NARROW] {
        let mut state = gone::room();
        state.status.room = Some("the-room-with-a-long-name".parse().unwrap());
        state.history.insert(
            0,
            gone::to(
                8_001,
                1,
                "reviewer@desk",
                &"word ".repeat(40),
                Delivery::Delivered,
            ),
        );
        let mut stage = Stage::new(Some(state), size);
        stage.view("Chats");
        if size == NARROW && stage.shows("Back") {
            stage.click("Back");
        }
        stage.settle();
        let row = at(&stage, REVIEWER);
        let facts = at(&stage, "desk, the-room-with-a-long-name, Reviewer, WEB");
        assert!(row.contains_rect(facts), "{facts} in {row}");
    }
}

#[test]
fn the_chat_of_an_agent_closes_when_it_is_removed() {
    let mut stage = Stage::new(Some(data::busy()), WIDE);
    stage.view("Chats");
    stage.reach(REVIEWER);
    stage.wait_for("Write to Code reviewer on desk");
    stage.daemon.as_ref().unwrap().change(|state| {
        let agents = &mut state.status.machines[0].agents;
        agents.retain(|one| one.name.as_str() != "reviewer");
    });
    stage.wait_for("Removed agents (1)");
    stage.settle();
    hides(&stage, &["was removed from this room"]);
}
