//! The list of chats, its menus, removed agents, and what failed by itself.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton};
use egui_kittest::kittest::Queryable;

use super::{
    Shots, open,
    support::{State, cards, gone, stage::Stage, warns},
};

const SIZES: [(f32, f32); 3] = [(360.0, 780.0), (760.0, 820.0), (1280.0, 860.0)];

pub fn right_click(stage: &mut Stage, name: &str) {
    let mut all = stage.window.get_all_by_label_contains(name);
    let pos = all.next().unwrap().rect().center();
    drop(all);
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

fn to_the_end(stage: &mut Stage) {
    stage.window.hover_at(egui::pos2(200.0, 400.0));
    stage.window.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -2_000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    stage.settle();
    stage.settle();
}

pub fn all(shots: &Shots) {
    for (width, height) in SIZES {
        for (theme, look) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            let stage = |state: State| {
                let mut stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage.view("Chats");
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("{width}-{look}-{name}"));
            };
            let mut one = stage(gone::room());
            save(&mut one, "list");
            right_click(&mut one, "Code reviewer, reviewer@desk");
            save(&mut one, "menu");
            one.key(Key::Escape);
            right_click(&mut one, "Whole room: home, @all");
            save(&mut one, "menu-all");
            one.key(Key::Escape);
            // The list makes only the lines that are in the window.
            to_the_end(&mut one);
            one.reach(gone::LINE);
            to_the_end(&mut one);
            save(&mut one, "removed");
            right_click(&mut one, "a1-lp, a1-lp@desk");
            save(&mut one, "removed-menu");
            one.key(Key::Escape);
            one.reach("a1-lp, a1-lp@desk");
            save(&mut one, "removed-open");
            let mut one = open(Some(cards::quiet()), (width, height));
            one.window.ctx.set_theme(theme);
            one.view("Agents");
            warns::warn(&mut one, "desk", &warns::disk("/"));
            save(&mut one, "one-warning");
            warns::fail(&mut one, "the folder is gone");
            save(&mut one, "fault-and-warning");
            warns::warn(&mut one, "laptop", &warns::memory());
            warns::warn(&mut one, "desk", &warns::hot(1_010));
            save(&mut one, "fault-and-three");
            one.click(&format!("Show details: {}", warns::FAILED));
            save(&mut one, "fault-details");
            one.click("Dismiss");
            save(&mut one, "three-warnings");
            one.click("Show them: 3 warnings");
            save(&mut one, "three-open");
        }
    }
}
