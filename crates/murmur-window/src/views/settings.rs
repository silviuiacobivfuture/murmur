//! Machines and agents, the web page and phones, notifications and appearance.
//! What belongs to one room is on its page, see `room_page.rs`.

use std::sync::Arc;

use eframe::egui::{Align, Id, Layout, Rect, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2};
use murmur_proto::{GUIDE, Status};

use crate::{
    action::show_path,
    app::App,
    icons,
    kit::{self, Button, segmented},
    overlays::{Overlay, files::FilePicker},
    prefs::{At, Look},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    super::header(app, ui, "Settings", "", |_, _| {});
    kit::column(ui, "settings", f32::INFINITY, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, (title, about, contents)) in PARTS.iter().enumerate() {
            part(ui, index, title, about, |ui| contents(app, ui, &status));
        }
        ui.add_space(8.0);
        kit::faint(
            ui,
            format!("murmur {}", text::one_line(&status.version, 40)),
        );
    });
}

type Contents = fn(&mut App, &mut Ui, &Arc<Status>);

/// What it is about, and beside or below it what can be set.
const PARTS: [(&str, &str, Contents); 11] = [
    (
        GUIDE,
        "What is done, and what is left until your room works.",
        |app, ui, _| kit::card(ui, |ui| super::guide::setting(app, ui)),
    ),
    (
        "Machines and agents",
        "Changes work from any machine in the room.",
        |app, ui, status| {
            super::fleet::update_all(app, ui, status);
            for machine in &status.machines {
                let guess = 90.0 + 57.0 * (1 + machine.agents.len()) as f32;
                kit::lazily(ui, ("machine", machine.id), guess, |ui| {
                    kit::card_of_rows(ui, |ui| super::machines::card(app, ui, machine));
                });
            }
        },
    ),
    (
        "Rooms",
        "Name, people, password, PIN, networks, lead and storage.",
        |app, ui, status| kit::card(ui, |ui| super::places::show(app, ui, status)),
    ),
    (
        "Defaults for new rooms",
        "Changing them changes no room that is there.",
        |app, ui, _| kit::card(ui, |ui| super::defaults::show(app, ui)),
    ),
    (
        "Who gets a message",
        "When you let murmur choose the agent for your words.",
        |app, ui, _| kit::card(ui, |ui| super::router::show(app, ui)),
    ),
    (
        "Web page",
        "Check on your agents from a phone in the same tailnet.",
        |app, ui, status| kit::card(ui, |ui| super::mobile::show(app, ui, status)),
    ),
    (
        "Tasks and Plane",
        "What your agents work on, in a list that you see too.",
        |app, ui, status| kit::card(ui, |ui| super::updates::plane(app, ui, status)),
    ),
    (
        "Notifications",
        "How this machine tells you that an agent needs you.",
        |app, ui, status| kit::card(ui, |ui| super::popups::show(app, ui, status.popups)),
    ),
    (
        "New versions",
        "murmur tells you when there is one.",
        |app, ui, status| kit::card(ui, |ui| super::updates::settings(app, ui, status)),
    ),
    (
        "Experimental",
        "May change or go away.",
        |app, ui, status| {
            kit::card(ui, |ui| super::sending::show(app, ui, status.fast_sending));
        },
    ),
    ("This window", "Kept on this machine.", |app, ui, _| {
        kit::card(ui, |ui| window(app, ui))
    }),
];

/// From this width on the title has a column of its own.
const BESIDE: f32 = 960.0;
const LABELS: f32 = 260.0;
const GAP: f32 = 40.0;

fn part(ui: &mut Ui, index: usize, title: &str, about: &str, contents: impl FnOnce(&mut Ui)) {
    let id = Id::unique(("settings", index));
    let is_wide = ui.available_width() >= BESIDE;
    if is_wide && index > 0 {
        kit::divider(ui);
    }
    ui.add_space(if is_wide { 20.0 } else { 8.0 });
    let place = ui.available_rect_before_wrap();
    let label = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        kit::heading(ui, title);
        kit::note(ui, about);
    };
    let drawn = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        if !is_wide {
            ui.scope(label);
            contents(ui);
            return;
        }
        let mut beside = place;
        beside.min.x += LABELS + GAP;
        let cards = ui.scope_builder(UiBuilder::new().max_rect(beside), contents);
        // It stays in sight as long as what it is about.
        let last = (cards.response.rect.bottom() - LOWEST).max(place.top());
        let top = (ui.clip_rect().top() + 6.0).clamp(place.top(), last) + 14.0;
        let size = Vec2::new(LABELS, LOWEST - 14.0);
        let place = Rect::from_min_size(pos2(place.left(), top), size);
        label(&mut ui.new_child(UiBuilder::new().max_rect(place)));
    });
    let rect = drawn.response.rect;
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    response.widget_info(|| WidgetInfo::labeled(Role::Group, true, title));
    kit::marks::note(ui, id, rect, false);
    let around = rect.expand2(Vec2::new(8.0, 6.0));
    kit::focus_ring(ui, &response.with_new_rect(around), theme::ROUND);
    ui.add_space(20.0);
}

/// Room for a title and what it is about.
const LOWEST: f32 = 90.0;

pub fn window(app: &mut App, ui: &mut Ui) {
    kit::controls(ui, |ui| {
        kit::text(ui, "Theme", theme::medium(theme::BODY), None);
        let options = [
            (Look::Dark, icons::MOON, "Dark"),
            (Look::Light, icons::SUN, "Light"),
            (Look::System, icons::CIRCLE_HALF, "System"),
        ];
        if let Some(look) = segmented(ui, &options, Some(app.prefs.theme)) {
            app.prefs.theme = look;
            ui.ctx().set_theme(look);
            app.save_prefs();
        }
    });
    kit::divider(ui);
    where_it_opens(app, ui);
    kit::divider(ui);
    kit::controls(ui, |ui| {
        kit::text(ui, "Layout", theme::medium(theme::BODY), None);
        let options = [
            (crate::prefs::Layout::Murmur, icons::HOUSE, "murmur"),
            (crate::prefs::Layout::Herdr, icons::STACK, "herdr"),
        ];
        if let Some(layout) = segmented(ui, &options, Some(app.prefs.layout)) {
            app.set_layout(layout);
        }
    });
    kit::faint(ui, "herdr shows several agents side by side");
    kit::divider(ui);
    letters(app, ui);
    kit::divider(ui);
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if ui.add(Button::new("Change").icon(icons::FOLDER)).clicked() {
                app.overlay = Some(Overlay::Files(FilePicker::folder(
                    app.save_folder(),
                    ui.ctx(),
                )));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Save files to", theme::medium(theme::BODY), None);
                kit::text(
                    ui,
                    show_path(&app.save_folder()),
                    theme::regular(theme::BODY),
                    Some(Tone::Plain),
                );
            });
        });
    });
}

fn where_it_opens(app: &mut App, ui: &mut Ui) {
    if app.in_i3 {
        kit::note(ui, "i3 decides where this window is.");
        return;
    }
    kit::controls(ui, |ui| {
        kit::text(ui, "Window", theme::medium(theme::BODY), None);
        let options = [
            (At::Middle, icons::FRAME_CORNERS, "In the middle"),
            (At::Edge, icons::SQUARE_HALF, "At the right edge"),
        ];
        if let Some(at) = segmented(ui, &options, Some(app.prefs.at())) {
            app.prefs.at = Some(at);
            app.save_prefs();
        }
    });
    kit::note(ui, "A change counts from the next time it opens.");
}

fn letters(app: &mut App, ui: &mut Ui) {
    const NAME: &str = "Keys of one letter";
    kit::controls(ui, |ui| {
        kit::text(ui, NAME, theme::medium(theme::BODY), None);
        let options = [
            (true, icons::KEYBOARD, "On"),
            (false, icons::PROHIBIT, "Off"),
        ];
        if let Some(letters) = segmented(ui, &options, Some(app.prefs.has_letters())) {
            app.prefs.letters = Some(letters);
            app.save_prefs();
        }
    });
    kit::faint(ui, "Off if you speak to this machine instead of typing");
}
