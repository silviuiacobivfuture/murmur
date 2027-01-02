//! The MCP servers of an agent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{ClaudeChange, ClaudeScope, DriveAsk, McpValue, Request};
use support::{
    State, data,
    look::{SIZE, shows},
    stage::Stage,
};

const AGENT: &str = "api-refactor@desk";

fn sheet(state: State, size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(state), size);
    stage.ctrl(Key::N);
    stage.write(AGENT);
    stage.key(Key::Enter);
    stage.wait_for("Usage of api-refactor@desk.");
    stage.write("/mcp");
    stage.key(Key::Enter);
    stage.wait_for("MCP servers: api-refactor@desk");
    stage.wait_for("It needs a login");
    stage
}

/// What was asked to change, and whether with a yes and a password.
fn changes(stage: &Stage) -> Vec<(ClaudeChange, bool, bool)> {
    let all = stage.seen().into_iter();
    all.filter_map(|request| match request {
        Request::Drive(DriveAsk::Change {
            change,
            sure,
            password,
            ..
        }) => Some((*change, sure, password.is_some())),
        _ => None,
    })
    .collect()
}

#[test]
fn the_command_and_the_menu_open_the_list() {
    for size in [SIZE, (360.0, 740.0)] {
        let mut stage = sheet(data::busy(), size);
        assert!(!stage.holds("/mcp"));
        shows(&stage, &["db", "Connected", "npx -y shop-db", "2 tools"]);
        stage.key(Key::Escape);
        stage.wait_until_gone("MCP servers: ");
        stage.act("More for api-refactor@desk", "MCP servers");
        stage.wait_for("MCP servers: api-refactor@desk");
        assert!(changes(&stage).is_empty());
    }
}

#[test]
fn a_login_shows_the_command_for_that_machine() {
    let mut stage = sheet(data::busy(), SIZE);
    stage.reach("Log in: prices");
    stage.wait_for("cd /home/ann/shop && claude mcp login prices");
}

#[test]
fn what_the_claude_does_itself_needs_no_question() {
    let mut stage = sheet(data::busy(), SIZE);
    stage.reach("Turn off: db");
    stage.wait_for("does it when its turn is over");
    let off = ClaudeChange::TurnServer {
        name: "db".into(),
        on: false,
    };
    assert_eq!(changes(&stage), [(off, true, false)]);
}

#[test]
fn to_remove_one_says_first_what_goes() {
    let mut stage = sheet(data::busy(), SIZE);
    stage.reach("Remove: db");
    stage.wait_for("Remove db?");
    shows(&stage, &["db and its keys go out of Claude Code."]);
    stage.reach("Remove it");
    stage.wait_for("The server db is removed.");
    let gone = ClaudeChange::RemoveServer {
        name: "db".into(),
        scope: ClaudeScope::All,
    };
    let expected = [(gone.clone(), false, false), (gone, true, false)];
    assert_eq!(changes(&stage), expected);
}

/// The window never had the key, so it says only that it stays.
#[test]
fn a_changed_server_keeps_its_key_and_needs_the_password() {
    let mut stage = sheet(data::busy(), SIZE);
    stage.reach("Change: db");
    stage.wait_for("Change db");
    stage.reach("Go on");
    stage.wait_for("Save db?");
    stage.reach("Save it");
    stage.settle();
    assert_eq!(changes(&stage).len(), 1, "it needs the password first");
    stage.reach("Murmur password");
    stage.write("the password");
    stage.reach("Save it");
    stage.wait_for("The server db is saved.");
    let all = changes(&stage);
    let [_, (ClaudeChange::PutServer { server, .. }, true, true)] = &all[..] else {
        panic!("{} changes", all.len());
    };
    assert_eq!(server.env["DB_KEY"], McpValue::Kept);
}
