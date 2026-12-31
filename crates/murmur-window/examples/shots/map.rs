//! The map on Home and moving an agent, named and sized as the pictures of the page.

use eframe::egui::{self, Event, Key, PointerButton, Pos2, TouchId, TouchPhase, vec2};
use egui_kittest::kittest::Queryable;

use super::{
    Shots, open,
    support::{State, crowd, data, managed, people, stage::Stage},
};

const SIZES: [(f32, f32); 6] = [
    (320.0, 700.0),
    (360.0, 780.0),
    (390.0, 844.0),
    (430.0, 932.0),
    (700.0, 900.0),
    (1280.0, 800.0),
];

/// Three machines, five rooms and somebody who talks.
pub fn plain(rooms: usize) -> State {
    let mut state = data::busy();
    managed::managed(&mut state.status);
    crowd::rooms(&mut state.status, rooms);
    // What waits is above the map, and has pictures of its own.
    state.status.approvals.truncate(1);
    state.status.changes.clear();
    for (number, from, on, to, minutes) in [
        (71, "reviewer", "desk", "api-refactor@desk", 1),
        (72, "frontend", "laptop", "reviewer@desk", 2),
        (73, "design-tokens", "laptop", "docs@desk", 3),
    ] {
        let letter = data::Letter {
            from: Some(from),
            on,
            to,
            group: None,
            text: "The new build is ready.",
            state: murmur_proto::Delivery::Delivered,
        };
        let item = data::letter(number, minutes * data::MINUTE, &letter);
        state.history.insert(0, item);
    }
    state
}

/// Presses the last one that has this in its name, which is on the sheet.
fn tap(stage: &mut Stage, name: &str) {
    let mut found = stage.window.query_all_by_label_contains(name);
    found.next_back().expect(name).click();
    drop(found);
    stage.settle();
}

pub fn many(agents: usize) -> State {
    let mut state = plain(8);
    crowd::fill(&mut state.status, agents);
    state
}

/// Lifts what has this name and holds it over what has that one.
pub fn hold(stage: &mut Stage, from: &str, to: &str) -> Pos2 {
    let start = place(stage, from);
    stage.window.event(Event::PointerMoved(start));
    stage.window.event(press(start, true));
    stage.window.step();
    for by in [6.0, 12.0, 24.0] {
        stage
            .window
            .event(Event::PointerMoved(start + vec2(by, by)));
        stage.window.step();
    }
    let end = place(stage, to);
    stage.window.event(Event::PointerMoved(end));
    stage.settle();
    end
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn place(stage: &Stage, name: &str) -> Pos2 {
    let mut found = stage.window.query_all_by_label_contains(name);
    found.next_back().expect(name).rect().center()
}

fn touch(phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: TouchId(1),
        phase,
        pos,
        force: None,
    }
}

fn choose_shop(stage: &mut Stage) {
    let role = egui::accesskit::Role::Button;
    let row = stage.window.get_all_by_role_and_label(role, "shop");
    row.last().unwrap().click();
    stage.settle();
}

pub fn all(shots: &Shots) {
    let chosen = std::env::var("SIZES").unwrap_or_else(|_| "390,1280".into());
    let dark = std::env::var("THEMES").is_ok_and(|all| all.contains("dark"));
    for (width, height) in SIZES {
        if !chosen.split(',').any(|one| one == width.to_string()) {
            continue;
        }
        for (theme, look) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            if look == "dark" && !dark {
                continue;
            }
            let stage = |state: State, height: f32| {
                let mut stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage.settle();
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("{name}-{width}-{look}"));
            };
            save(&mut stage(people::shared(), height), "home");
            let mut state = plain(5);
            crowd::wait(&mut state.status);
            save(&mut stage(state, 1900.0), "map");
            for count in [1, 3, 7] {
                let mut state = plain(5);
                crowd::ask(&mut state.status, count);
                let mut one = stage(state, height);
                save(&mut one, &format!("asks-{count}"));
                one.click_on("Go to the map");
                one.settle();
                save(&mut one, &format!("asks-{count}-map"));
            }
            save(&mut stage(data::busy(), height), "one-room");
            let mut one = stage(people::shared(), 1500.0);
            one.ctrl(Key::N);
            one.write("reviewer@desk");
            one.key(Key::Enter);
            one.write("Half a thought");
            one.view("Home");
            save(&mut one, "again");
            save(&mut stage(many(1), height), "one-agent");
            save(&mut stage(many(50), 2600.0), "many");
            let mut one = stage(plain(5), height);
            one.view("Rooms");
            save(&mut one, "rooms");
            one.reach("Open home, ");
            save(&mut one, "room");
            sheets(&stage, &save, height);
        }
    }
}

fn sheets(stage: &impl Fn(State, f32) -> Stage, save: &impl Fn(&mut Stage, &str), height: f32) {
    let mut one = stage(plain(5), height);
    one.key(Key::M);
    save(&mut one, "choose-agent");
    tap(&mut one, "Code reviewer, reviewer@desk");
    save(&mut one, "choose-room");
    choose_shop(&mut one);
    save(&mut one, "sheet");
    let mut one = stage(plain(5), 1500.0);
    let end = hold(&mut one, "Code reviewer", "shop");
    save(&mut one, "drag");
    one.window.event(press(end, false));
    one.settle();
    save(&mut one, "dropped");
    // The start of a long press, for a phone.
    let mut one = stage(plain(5), 1500.0);
    let start = place(&one, "Code reviewer");
    one.window.event(touch(TouchPhase::Start, start));
    one.window.event(press(start, true));
    for _ in 0..4 {
        one.settle();
    }
    save(&mut one, "held");
    let mut state = plain(5);
    state.refuse = Some(data::failure(
        "arrange.no_room",
        "this machine is not in that room",
        "it left the room",
        "choose another room",
    ));
    let mut one = stage(state, height);
    one.key(Key::M);
    tap(&mut one, "Code reviewer, reviewer@desk");
    choose_shop(&mut one);
    one.click("Move");
    save(&mut one, "failed");
}
