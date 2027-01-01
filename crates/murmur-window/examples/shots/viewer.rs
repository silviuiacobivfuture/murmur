//! The viewer with each kind of file, and its editors, at two widths.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, vec2};

use egui_kittest::kittest::Queryable;

use super::{
    Shots, open,
    support::{chat, files, stage::Stage},
};

const FILES: [(&str, &str); 8] = [
    ("plan.md", "The plan"),
    ("codes.rs", "Says what went wrong"),
    ("prices.csv", "Part 1"),
    ("offer.pdf", "1 of 14"),
    ("login page.png", "480 × 300"),
    ("call.ogg", "Open in its program"),
    ("model.bin", "murmur cannot show"),
    ("empty.txt", "This file is empty."),
];

pub fn all(shots: &Shots) {
    for (width, look, theme) in [
        (360.0, "light", egui::Theme::Light),
        (360.0, "dark", egui::Theme::Dark),
        (1120.0, "light", egui::Theme::Light),
        (1120.0, "dark", egui::Theme::Dark),
    ] {
        let mut stage = open(Some(files::chat()), (width, 740.0));
        stage.window.ctx.set_theme(theme);
        stage.ctrl(Key::N);
        stage.write(chat::WITH);
        stage.key(Key::Enter);
        let mut save = |stage: &mut Stage, name: &str| {
            shots.save(stage, &format!("{name}-{width}-{look}"));
        };
        save(&mut stage, "chat");
        for (name, until) in FILES {
            stage.reach(&format!("Open {name}"));
            stage.wait_for(until);
            let more = if name.ends_with(".pdf") { 30 } else { 6 };
            (0..more).for_each(|_| stage.settle());
            let short = name.replace([' ', '.'], "-");
            save(&mut stage, &short);
            match name {
                "plan.md" | "codes.rs" => find(&mut stage, "code"),
                "prices.csv" => stage.click("Part 2"),
                _ => {
                    change(&mut stage, name, &short, &mut save);
                    stage.key(Key::Escape);
                    continue;
                }
            }
            save(&mut stage, &format!("{short}-found"));
            if !name.ends_with(".csv") {
                stage.key(Key::Escape);
            }
            change(&mut stage, name, &short, &mut save);
            stage.key(Key::Escape);
        }
    }
}

fn find(stage: &mut Stage, words: &str) {
    stage.ctrl(Key::F);
    stage.write(words);
    stage.wait_for("1 of ");
}

fn change(stage: &mut Stage, name: &str, short: &str, save: &mut impl FnMut(&mut Stage, &str)) {
    if !stage.shows("Edit") {
        return;
    }
    stage.click("Edit");
    stage.wait_for("Stop editing");
    stage.settle();
    if name.ends_with(".png") || name.ends_with(".pdf") {
        draw(stage);
    } else {
        if name.ends_with(".csv") {
            stage.key(Key::Enter);
        }
        stage.write("New ");
    }
    save(stage, &format!("{short}-edit"));
    if name == "plan.md" {
        stage.click("Close");
        save(stage, "asks");
        stage.click("Leave the changes");
        stage.reach("Open plan.md");
        stage.wait_for("The plan");
        return;
    }
    stage.click("Stop editing");
    if stage.shows("Leave the changes") {
        stage.click("Leave the changes");
    }
}

fn draw(stage: &mut Stage) {
    let picture = stage.window.get_by_label("The new picture").rect();
    let from = picture.center() - vec2(60.0, 40.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    stage.window.event(Event::PointerMoved(from));
    stage.window.event(button(from, true));
    stage.window.step();
    for step in 1..=12 {
        let to = from + vec2(10.0, 6.0) * step as f32;
        stage.window.event(Event::PointerMoved(to));
        stage.window.step();
    }
    stage.window.event(button(from + vec2(120.0, 72.0), false));
    stage.settle();
}
