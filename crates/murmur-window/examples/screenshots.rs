//! Draws every view and state off-screen and writes them as images:
//!
//!     cargo run -p murmur-window --example screenshots -- <folder> [agents | cards | chat | chats | dialogs | gallery | given | guide | herdr | home | inbox | looks | machines | managing | map | own | readme | router | settings | share | sounds | tasks | texts | tour | twins | viewer | way | widths | work]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "shots/agents.rs"]
mod agents;
#[path = "shots/dialogs.rs"]
mod boxes;
#[path = "shots/cards.rs"]
mod cards;
#[path = "shots/chat.rs"]
mod chat;
#[path = "shots/chats.rs"]
mod chats;
#[path = "shots/gallery.rs"]
mod gallery;
#[path = "shots/given.rs"]
mod given;
#[path = "shots/guide.rs"]
mod guide;
#[path = "shots/herdr.rs"]
mod herdr;
#[path = "shots/home.rs"]
mod home;
#[path = "shots/inbox.rs"]
mod inbox;
#[path = "shots/looks.rs"]
mod looks;
#[path = "shots/machines.rs"]
mod machines;
#[path = "shots/managing.rs"]
mod managing;
#[path = "shots/map.rs"]
mod map;
#[path = "shots/own.rs"]
mod own;
#[path = "shots/pictures.rs"]
mod pictures;
#[path = "shots/readme.rs"]
mod readme;
#[path = "shots/router.rs"]
mod router;
#[path = "shots/settings.rs"]
mod settings;
#[path = "shots/share.rs"]
mod share;
#[path = "shots/sounds.rs"]
mod sounds;
#[path = "../tests/support/mod.rs"]
mod support;
#[path = "shots/tasks.rs"]
mod tasks;
#[path = "shots/texts.rs"]
mod texts;
#[path = "shots/tour.rs"]
mod tour;
#[path = "shots/twins.rs"]
mod twins;
#[path = "shots/viewer.rs"]
mod viewer;
#[path = "shots/widths.rs"]
mod widths;
#[path = "shots/work.rs"]
mod work;

use std::{path::PathBuf, time::Duration};

use eframe::egui::{self, Key, Modifiers, pos2};
use egui_kittest::kittest::Queryable;
use support::{State, data, people, stage::Stage};

const LARGE: (f32, f32) = (1120.0, 740.0);
const SMALL: (f32, f32) = (460.0, 620.0);

/// The names of the pictures, and what is in them.
const VIEWS: [(&str, &str); 6] = [
    ("overview", "Agents"),
    ("conversations", "Chats"),
    ("clipboard", "Clipboard"),
    ("transfers", "Transfers"),
    ("approvals", "Inbox"),
    ("settings", "Settings"),
];

struct Shots(PathBuf);

impl Shots {
    fn save(&self, stage: &mut Stage, name: &str) {
        stage.settle();
        let image = stage.window.render().unwrap();
        image.save(self.0.join(format!("{name}.png"))).unwrap();
        println!("{name}");
    }
}

fn open(state: Option<State>, size: (f32, f32)) -> Stage {
    let mut stage = Stage::build(state, size, |b| b.with_pixels_per_point(1.5).wgpu());
    stage.settle();
    stage
}

fn main() {
    // The viewer starts this program again to look into a file.
    let arguments: Vec<String> = std::env::args().collect();
    if let Some(code) = murmur_view::child::run(&arguments) {
        std::process::exit(code.into());
    }
    let folder = std::env::args().nth(1).map(PathBuf::from);
    let folder = folder.expect("give a folder for the images");
    std::fs::create_dir_all(&folder).unwrap();
    support::stage::SYSTEM_FONTS.store(true, std::sync::atomic::Ordering::Relaxed);
    let shots = Shots(folder);
    match std::env::args().nth(2).as_deref() {
        Some("agents") => return agents::all(&shots),
        Some("cards") => return cards::all(&shots),
        Some("chat") => return chat::all(&shots),
        Some("chats") => return chats::all(&shots),
        Some("dialogs") => return boxes::all(&shots),
        Some("gallery") => return gallery::all(&shots),
        Some("given") => return given::all(&shots),
        Some("guide") => return guide::all(&shots),
        Some("herdr") => return herdr::all(&shots),
        Some("home") => return home::all(&shots),
        Some("inbox") => return inbox::all(&shots),
        Some("looks") => return looks::all(&shots),
        Some("machines") => return machines::all(&shots),
        Some("managing") => return managing::all(&shots),
        Some("map") => return map::all(&shots),
        Some("own") => return own::all(&shots),
        Some("readme") => return readme::all(&shots),
        Some("rooms") => return rooms(&shots),
        Some("router") => return router::all(&shots),
        Some("settings") => return settings::all(&shots),
        Some("share") => return share::all(&shots),
        Some("sounds") => return sounds::all(&shots),
        Some("tasks") => return tasks::all(&shots),
        Some("way") => return tasks::way::all(&shots),
        Some("texts") => return texts::all(&shots),
        Some("tour") => return tour::all(&shots),
        Some("twins") => return twins::all(&shots),
        Some("viewer") => return viewer::all(&shots),
        Some("widths") => return widths::all(&shots),
        Some("work") => return work::all(&shots),
        _ => {}
    }
    agents::all(&shots);
    cards::all(&shots);
    chats::all(&shots);
    gallery::all(&shots);
    herdr::all(&shots);
    home::all(&shots);
    machines::all(&shots);
    managing::all(&shots);
    map::all(&shots);
    work::all(&shots);
    router::all(&shots);
    tasks::all(&shots);
    twins::all(&shots);
    widths::all(&shots);
    views(&shots);
    pictures::all(&shots);
    widths::steering(&shots);
    nets(&shots);
    rooms(&shots);
    home::joining(&shots);
    dialogs(&shots);
    states(&shots);
    small(&shots);
    light(&shots);
}

fn choose(stage: &mut Stage, name: &str) {
    let role = egui::accesskit::Role::MenuItemRadio;
    stage.window.get_by_role_and_label(role, name).click();
}

/// Two rooms, one of another Human, and the dialogs of an invitation.
fn rooms(shots: &Shots) {
    for size in [(360.0, 740.0), (1280.0, 800.0)] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let mut stage = open(Some(people::shared()), size);
            stage.window.ctx.set_theme(theme);
            for view in ["Rooms", "Inbox"] {
                stage.view(view);
                shots.save(&mut stage, &format!("plus-{view}-{}-{look}", size.0));
            }
        }
    }
    for (size, name) in [(LARGE, "rooms"), (SMALL, "rooms-small")] {
        let mut stage = open(Some(people::shared()), size);
        shots.save(&mut stage, &format!("{name}-own"));
        stage.click_on("Choose a room, 1 waiting in others");
        shots.save(&mut stage, &format!("{name}-menu"));
        choose(&mut stage, "office");
        stage.wait_for("not yours");
        shots.save(&mut stage, &format!("{name}-of-ann"));
        stage.ctrl(Key::Num6);
        shots.save(&mut stage, &format!("{name}-of-ann-conversations"));
    }
    let mut stage = open(Some(people::shared()), LARGE);
    stage.ctrl(Key::Num6);
    stage.click("Code reviewer, reviewer@desk");
    shots.save(&mut stage, "rooms-message-of-bob");
    for (size, name) in [((1120.0, 1900.0), "rooms"), (SMALL, "rooms-small")] {
        let mut stage = open(Some(people::shared()), size);
        stage.ctrl(Key::Num9);
        shots.save(&mut stage, &format!("{name}-settings"));
        for (button, dialog) in [
            ("Invite somebody", "invite"),
            ("Accept an invitation", "accept"),
        ] {
            stage.window.get_by_label(button).scroll_to_me();
            stage.settle();
            shots.save(&mut stage, &format!("{name}-before-{dialog}"));
            stage.click(button);
            shots.save(&mut stage, &format!("{name}-{dialog}"));
            stage.key(Key::Escape);
        }
    }
    let mut stage = open(Some(people::shared()), (1120.0, 1900.0));
    stage.ctrl(Key::Num9);
    stage.click("Invite somebody");
    stage.write("erin");
    stage.key(Key::Tab);
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    shots.save(&mut stage, "rooms-code");
    stage.key(Key::Escape);
    stage.click_on("Choose a room, 1 waiting in others");
    choose(&mut stage, "office");
    stage.wait_for("not yours");
    shots.save(&mut stage, "rooms-of-ann-settings");
}

/// The settings with two trusted nets, and the question before switching.
fn nets(shots: &Shots) {
    let mut state = data::busy();
    state.status.net = Some("home".parse().unwrap());
    let mut stage = open(Some(state), (1120.0, 1500.0));
    stage.ctrl(Key::Num9);
    shots.save(&mut stage, "nets-settings");
    stage.click("Switch this machine to home");
    shots.save(&mut stage, "nets-switch");
}

fn views(shots: &Shots) {
    let mut stage = open(Some(data::busy()), LARGE);
    for (index, (name, key)) in VIEWS.into_iter().enumerate() {
        stage.view(key);
        shots.save(&mut stage, &format!("{:02}-{name}", index + 1));
    }
    scroll(&mut stage, 700.0, -2_000.0);
    shots.save(&mut stage, "08-settings-end");

    stage.ctrl(Key::Num6);
    stage.ctrl(Key::K);
    stage.write("@web");
    stage.key(Key::Enter);
    stage.write("The freeze moves to 18:00.\nPlease finish the open reviews first.");
    shots.save(&mut stage, "09-conversation-group-draft");
    stage.key(Key::Enter);
    shots.save(&mut stage, "10-conversation-group-sent");
    stage.ctrl(Key::Num7);
    stage.ctrl(Key::F);
    stage.write("service-7 ");
    std::thread::sleep(Duration::from_millis(300));
    shots.save(&mut stage, "11-clipboard-search");
}

fn scroll(stage: &mut Stage, x: f32, amount: f32) {
    stage.window.hover_at(pos2(x, 500.0));
    stage.window.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, amount),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    stage.settle();
}

fn dialogs(shots: &Shots) {
    let mut stage = open(Some(data::busy()), LARGE);
    stage.key(Key::F1);
    shots.save(&mut stage, "20-help");
    stage.key(Key::Escape);
    stage.ctrl(Key::K);
    stage.write("re");
    shots.save(&mut stage, "21-go-to");
    stage.key(Key::Escape);
    stage.view("Rooms");
    stage.reach("New room");
    shots.save(&mut stage, "22-new-room");
    stage.key(Key::Escape);
    stage.ctrl(Key::Num9);
    // Only what can be seen can be clicked.
    let pair = stage.window.get_by_label("Open the page on a phone");
    pair.scroll_to_me();
    stage.settle();
    stage.click("Open the page on a phone");
    shots.save(&mut stage, "23-on-a-phone");
    stage.key(Key::Escape);
    scroll(&mut stage, 700.0, 4_000.0);
    stage.machine("desk");
    stage.act("More for desk", "Rename");
    shots.save(&mut stage, "24-rename-machine");
    stage.key(Key::Escape);
    stage.about("api-refactor@desk");
    stage.act("More for api-refactor@desk", "Remove from the room");
    shots.save(&mut stage, "25-remove-agent");
    stage.key(Key::Escape);
    stage.ctrl(Key::Num6);
    stage.ctrl(Key::O);
    stage.write(concat!(env!("CARGO_MANIFEST_DIR"), "/"));
    shots.save(&mut stage, "26-attach-files");
}

fn states(shots: &Shots) {
    let mut stage = open(None, LARGE);
    shots.save(&mut stage, "30-daemon-not-running");
    let mut none = data::empty();
    none.status.room = None;
    shots.save(&mut open(Some(none), LARGE), "31-no-room");
    let mut stage = open(Some(data::empty()), LARGE);
    for (key, name) in [
        ("Agents", "32-empty-overview"),
        ("Chats", "33-empty-conversations"),
        ("Clipboard", "34-empty-clipboard"),
        ("Transfers", "35-empty-transfers"),
        ("Inbox", "37-empty-approvals"),
    ] {
        stage.view(key);
        shots.save(&mut stage, name);
    }
    let mut stage = open(Some(data::busy()), LARGE);
    stage.daemon = None;
    stage.wait_for("Disconnected");
    shots.save(&mut stage, "38-disconnected");

    let mut state = data::busy();
    state.refuse = Some(data::failure(
        "peer.unreachable",
        "build-box cannot be reached",
        "it has not answered for 200 minutes, and its last known address no longer responds",
        "check that it is running and connected to the tailnet, then try again",
    ));
    let mut stage = open(Some(state), LARGE);
    stage.ctrl(Key::Num6);
    stage.write("Is the build done?");
    stage.key(Key::Enter);
    shots.save(&mut stage, "39-send-failed");

    let mut state = data::busy();
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    let mut stage = open(Some(state), LARGE);
    stage.ctrl(Key::Num6);
    stage.write("Is the build done?");
    stage.key(Key::Enter);
    stage.write("1234");
    stage.key(Key::Enter);
    shots.save(&mut stage, "40-pin-wrong");

    let mut stage = open(Some(data::busy()), LARGE);
    let input = stage.window.input_mut();
    input.hovered_files.push(egui::HoveredFile {
        path: Some("/tmp/a".into()),
        ..Default::default()
    });
    stage.window.hover_at(pos2(500.0, 215.0));
    shots.save(&mut stage, "41-dragging-files");

    widths::long_names(shots);
}

fn small(shots: &Shots) {
    let mut stage = open(Some(data::busy()), SMALL);
    for (index, (name, key)) in VIEWS.into_iter().enumerate() {
        stage.view(key);
        shots.save(&mut stage, &format!("{}-small-{name}", 50 + index));
    }
    stage.ctrl(Key::N);
    stage.write("frontend@");
    stage.key(Key::Enter);
    shots.save(&mut stage, "57-small-conversation");
}

fn light(shots: &Shots) {
    let mut stage = open(Some(data::busy()), LARGE);
    stage.window.ctx.set_theme(egui::Theme::Light);
    for (key, name) in [
        ("Agents", "60-light-overview"),
        ("Chats", "61-light-conversations"),
        ("Inbox", "62-light-approvals"),
        ("Settings", "63-light-settings"),
    ] {
        stage.view(key);
        shots.save(&mut stage, name);
    }
}
