//! Every screen and every dialog of the window, with what leads there. The tests
//! measure them, and the pictures show them.

mod states;

use std::time::Duration;

use eframe::egui::{Color32, Key, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};

pub use self::states::*;
use super::{State, chat, data, people, stage::Stage};

/// A phone, a tablet and a computer.
pub const SIZES: [(f32, f32); 3] = [(360.0, 740.0), (760.0, 900.0), (1280.0, 800.0)];

/// The fill of a main button, dark and light.
pub const INK: [Color32; 2] = [
    Color32::from_rgb(0xe9, 0xeb, 0xf0),
    Color32::from_rgb(0x1b, 0x1e, 0x25),
];

pub const AGENT: &str = "api-refactor@desk";

/// What a picture is called, what the daemon has, and how the Human gets there.
pub struct Stop {
    pub name: &'static str,
    pub state: fn() -> State,
    pub open: fn(&mut Stage),
}

const fn stop(name: &'static str, state: fn() -> State, open: fn(&mut Stage)) -> Stop {
    Stop { name, state, open }
}

/// Runs one of the actions that the palette has.
pub fn deed(stage: &mut Stage, name: &str) {
    stage.ctrl(Key::K);
    stage.write(name);
    stage.key(Key::Enter);
    stage.settle();
}

fn to(stage: &mut Stage, who: &str) {
    stage.ctrl(Key::N);
    stage.write(who);
    stage.key(Key::Enter);
}

fn machine(stage: &mut Stage, name: &str) {
    stage.machine(name);
    stage.wait_for("Check and repair");
}

/// Brings what has this in its name into view, and presses it.
fn press(stage: &mut Stage, part: &str) {
    let mut all = stage.window.query_all_by_label_contains(part);
    all.next().expect(part).scroll_to_me();
    drop(all);
    stage.settle();
    stage.click_on(part);
}

/// The switch beside a name.
fn switch(stage: &mut Stage, name: &str, option: &str) {
    stage.window.get_by_label(name).scroll_to_me();
    stage.settle();
    let row = stage.window.get_by_label(name).rect().center().y;
    let away = |rect: eframe::egui::Rect| (rect.center().y - row).abs();
    let all = stage.window.query_all_by_label(option);
    let near = all.min_by(|a, b| away(a.rect()).total_cmp(&away(b.rect())));
    near.unwrap().click();
    stage.settle();
}

fn is_there(stage: &Stage, role: Role, start: &str) -> bool {
    let mut all = stage.window.query_all_by_role(role);
    all.any(|node| {
        let label = node.accesskit_node().label();
        label.is_some_and(|label| label.starts_with(start))
    })
}

fn room(stage: &mut Stage, button: &str) {
    stage.room("home");
    stage.reach(button);
}

fn docs_of_ann(stage: &mut Stage) {
    stage.view("Rooms");
    stage.reach("Open the Room of ann, ");
    stage.reach("Open docs, ");
}

fn password(stage: &mut Stage) {
    stage.setting("Access");
    stage.reach("Password and machines");
}

/// The screens.
pub const VIEWS: &[Stop] = &[
    stop("home", full, |stage| stage.view("Inbox")),
    stop("home-claude", asked, |stage| {
        stage.view("Inbox");
        stage.reach("Another answer");
    }),
    stop("home-empty", empty, |stage| stage.view("Inbox")),
    stop("home-failing", failing, |stage| stage.view("Inbox")),
    stop("home-locked", locked, |stage| stage.view("Inbox")),
    stop("home-no-room", no_room, |_| {}),
    stop("agents", full, |stage| stage.view("Agents")),
    stop("agents-empty", empty, |stage| stage.view("Agents")),
    stop("agents-failing", failing, |stage| stage.view("Agents")),
    stop("agents-starting", starting, |stage| stage.view("Agents")),
    stop("tasks", full, |stage| stage.view("Tasks")),
    stop("tasks-empty", empty, |stage| stage.view("Tasks")),
    stop("tasks-failing", failing, |stage| stage.view("Tasks")),
    stop("tasks-way", way, |stage| stage.view("Tasks")),
    stop("task", full, |stage| {
        stage.view("Tasks");
        press(stage, "SHOP-9, ");
        stage.wait_for("What happened");
    }),
    stop("messages", full, |stage| stage.view("Chats")),
    stop("messages-empty", empty, |stage| stage.view("Chats")),
    stop("messages-failing", failing, |stage| {
        to(stage, "docs@desk");
        stage.write("Is the build done?");
        stage.key(Key::Enter);
    }),
    stop("talk", talk, |stage| to(stage, chat::WITH)),
    stop("talk-stopped", chat::stopped, |stage| to(stage, chat::WITH)),
    stop("rooms", full, |stage| stage.view("Rooms")),
    stop("rooms-empty", empty, |stage| stage.view("Rooms")),
    stop("rooms-failing", failing, |stage| stage.view("Rooms")),
    stop("room", full, |stage| stage.room("home")),
    stop("room-empty", empty, |stage| stage.room("home")),
    stop("room-failing", failing, |stage| stage.room("home")),
    stop("machines", full, |stage| stage.view("Machines")),
    stop("machines-empty", empty, |stage| stage.view("Machines")),
    stop("machines-failing", failing, |stage| stage.view("Machines")),
    stop("machine", full, |stage| machine(stage, "desk")),
    stop("machine-other", full, |stage| stage.machine("build-box")),
    stop("clipboard", full, |stage| stage.view("Clipboard")),
    stop("clipboard-empty", empty, |stage| stage.view("Clipboard")),
    stop("transfers", chat::transfers, |stage| {
        stage.view("Transfers")
    }),
    stop("transfers-empty", empty, |stage| stage.view("Transfers")),
    stop("settings", full, |stage| stage.setting("Notifications")),
    stop("settings-empty", empty, |stage| {
        stage.setting("Notifications")
    }),
    stop("settings-failing", failing, |stage| {
        stage.setting("Notifications")
    }),
    stop("more", full, |stage| {
        if is_there(stage, Role::Button, "More, ") {
            stage.reach("More, ");
        }
    }),
    stop("work", full, |stage| stage.open_work(AGENT)),
    stop("work-locked", locked, |stage| stage.open_work(AGENT)),
    stop("work-failing", failing, |stage| stage.open_work(AGENT)),
    stop("agent", full, |stage| stage.about(AGENT)),
    stop("agent-failing", failing, |stage| stage.about(AGENT)),
    stop("plane", full, |stage| stage.open_plane()),
    stop("plane-new", empty, |stage| stage.open_plane()),
    stop("plane-failing", failing, |stage| stage.open_plane()),
    stop("guide", new_room, |stage| stage.view("Inbox")),
    stop("search", full, |stage| {
        deed(stage, "Search messages");
        stage.write("page");
        std::thread::sleep(Duration::from_millis(300));
        stage.settle();
    }),
    stop("search-empty", empty, |stage| {
        deed(stage, "Search messages")
    }),
    stop("past", full, |stage| deed(stage, "See what was decided")),
    stop("text", full, |stage| {
        deed(stage, "Text for all agents");
        stage.wait_for(" of 4000");
    }),
    stop("away", full, |stage| {
        stage.daemon = None;
        stage.wait_for(super::stage::LOST);
    }),
    stop("plane-key", full, |stage| {
        machine(stage, "desk");
        stage.reach("Replace: Key of Plane");
    }),
    stop("room-edit", full, |stage| room(stage, "Edit Purpose")),
    stop("shared-room", borrowed, |stage| {
        stage.view("Rooms");
        stage.reach("Open the Room of ann, ");
    }),
    stop("shared-agent", borrowed, docs_of_ann),
    stop("shared-view-only", only_viewed, docs_of_ann),
];

/// The dialogs, each above the screen that leads there.
pub const OVERLAYS: &[Stop] = &[
    stop("help", full, |stage| stage.key(Key::F1)),
    stop("finder", full, |stage| {
        stage.ctrl(Key::K);
        stage.write("re");
    }),
    stop("finder-nothing", empty, |stage| {
        stage.ctrl(Key::K);
        stage.write("xyzzy");
    }),
    stop("write", full, |stage| stage.ctrl(Key::N)),
    stop("router", people::shared, |stage| {
        stage.ctrl(Key::N);
        stage.key(Key::Enter);
    }),
    stop("router-failing", unanswered, |stage| {
        stage.ctrl(Key::N);
        stage.key(Key::Enter);
        stage.write("Send me the numbers of May");
        stage.key(Key::Enter);
    }),
    stop("files", full, |stage| {
        deed(stage, "Share files");
        stage.write(concat!(env!("CARGO_MANIFEST_DIR"), "/"));
    }),
    stop("share-text", full, |stage| deed(stage, "Share a text")),
    stop("new-task", full, |stage| deed(stage, "New task")),
    stop("new-agent", full, |stage| deed(stage, "New agent")),
    stop("new-agent-failing", failing, |stage| {
        deed(stage, "New agent")
    }),
    stop("members", full, |stage| deed(stage, "Add agents")),
    stop("move-agent", full, |stage| deed(stage, "Move an agent to")),
    stop("move-room", full, |stage| {
        deed(stage, "Move an agent to");
        stage.key(Key::Enter);
    }),
    stop("new-room", full, |stage| deed(stage, "New room")),
    stop("join-room", full, |stage| deed(stage, "Join a room")),
    stop("accept", full, |stage| deed(stage, "Accept an invitation")),
    stop("on phone", full, |stage| {
        deed(stage, "Open the page on a phone")
    }),
    stop("login", failing, |stage| {
        password(stage);
        stage.reach("Enter it");
    }),
    stop("password", full, |stage| {
        password(stage);
        stage.act("Change the password, or log out", "Change the password");
    }),
    stop("password-forgot", full, |stage| {
        password(stage);
        stage.act("Change the password, or log out", "Forgot the password");
    }),
    stop("own-remove", full, |stage| {
        password(stage);
        stage.reach("Remove laptop everywhere");
    }),
    stop("own-find", full, |stage| {
        password(stage);
        stage.reach("Find my other machines");
    }),
    stop("own-rooms", full, |stage| {
        password(stage);
        stage.reach("Choose the rooms of this machine");
    }),
    stop("pin", full, |stage| room(stage, "Set a PIN")),
    stop("unlock", locked, |stage| stage.key(Key::L)),
    stop("rename-agent", full, |stage| {
        stage.about(AGENT);
        stage.act("More for api-refactor@desk", "Rename");
    }),
    stop("remove-agent", full, |stage| {
        stage.about(AGENT);
        stage.act("More for api-refactor@desk", "Remove from the room");
    }),
    stop("rename-machine", full, |stage| {
        stage.machine("desk");
        stage.act("More for desk", "Rename");
    }),
    stop("leave", full, |stage| room(stage, "Leave this room")),
    stop("invite", full, |stage| room(stage, "Invite somebody")),
    stop("net", full, |stage| room(stage, "Switch this machine to ")),
    stop("change", changing, |stage| {
        stage.view("Inbox");
        // A small window shows one card at a time.
        while !stage.shows("See what it does") {
            stage.click("Next");
        }
        stage.reach("See what it does");
    }),
    stop("default", full, |stage| {
        stage.setting("Agents");
        stage.reach("Set the default PIN");
    }),
    stop("limits", full, |stage| {
        machine(stage, "desk");
        stage.reach("Change: History");
    }),
    stop("restart", full, |stage| {
        machine(stage, "desk");
        stage.reach("Restart murmur");
    }),
    stop("at-login", full, |stage| {
        machine(stage, "desk");
        switch(stage, "Start murmur at login", "Off");
        stage.wait_for("Do not start murmur at login on desk?");
    }),
    stop("disconnect", full, |stage| {
        stage.open_plane();
        stage.wait_for("Your accounts");
        stage.reach("Disconnect: shop");
    }),
    stop("quit", data::busy, |stage| {
        to(stage, AGENT);
        stage.write("Half a thought");
        // Out of the field, on a phone back to the list, and out of the window.
        for _ in 0..4 {
            if !stage.shows("not sent yet") {
                stage.key(Key::Escape);
            }
        }
    }),
    stop("give", people::shared, |stage| {
        room(stage, "Share this room")
    }),
    stop("guest-rename", borrowed, |stage| {
        docs_of_ann(stage);
        stage.act("More for docs@laptop", "Rename");
    }),
    stop("guest-policy", borrowed, |stage| {
        docs_of_ann(stage);
        stage.act("More for docs@laptop", "Change the policy");
    }),
];
