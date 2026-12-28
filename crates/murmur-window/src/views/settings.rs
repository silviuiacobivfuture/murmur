//! Appearance, machines and agents, the web page and phones.

use eframe::egui::{Align, Layout, Ui};

use crate::{
    action::{PinChange, show_path},
    app::App,
    icons,
    kit::{self, Button, segmented},
    overlays::{Overlay, files::FilePicker, pin::PinPrompt},
    prefs::{At, Look},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    super::header(ui, "Settings", "", |_| {});
    kit::column(ui, "settings", theme::WIDEST, |ui| {
        section(
            ui,
            "Machines and agents",
            "Changes work from any machine in the session.",
        );
        super::fleet::update_all(app, ui, &status);
        for machine in &status.machines {
            ui.push_id(machine.id.0, |ui| {
                kit::card(ui, |ui| super::machines::card(app, ui, machine));
            });
        }
        section(ui, "Humans", "Everybody who takes part in this session.");
        kit::card(ui, |ui| super::humans::show(app, ui, &status));
        section(
            ui,
            "Sessions",
            "This machine can be in several. Each agent is in one of them.",
        );
        kit::card(ui, |ui| super::places::show(app, ui, &status));
        section(
            ui,
            "Trusted nets",
            "The networks this session may live on. It belongs to one at a time.",
        );
        kit::card(ui, |ui| super::nets::show(app, ui, &status));
        section(
            ui,
            "Web page",
            "Check on your agents from a phone in the same tailnet.",
        );
        kit::card(ui, |ui| super::mobile::show(app, ui, &status));
        section(
            ui,
            "Main machine and home",
            "What only one machine can do at a time.",
        );
        super::roles::settings(app, ui, &status);
        section(
            ui,
            "PIN",
            "Stops agents with shell access from acting as you.",
        );
        kit::card(ui, |ui| control_pin(app, ui, status.pin_set));
        section(
            ui,
            "Notifications",
            "How this machine tells you that an agent needs you.",
        );
        kit::card(ui, |ui| super::popups::show(app, ui, status.popups));
        section(ui, "Storage", "How much this machine keeps.");
        kit::card(ui, |ui| super::storage::show(app, ui));
        section(ui, "Experimental", "May change or go away.");
        kit::card(ui, |ui| super::sending::show(app, ui, status.fast_sending));
        section(ui, "This window", "");
        kit::card(ui, |ui| window(app, ui));
        ui.add_space(8.0);
        kit::faint(
            ui,
            format!("murmur {}", text::one_line(&status.version, 40)),
        );
    });
}

fn section(ui: &mut Ui, title: &str, about: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        kit::heading(ui, title);
        kit::faint(ui, about);
    });
}

fn control_pin(app: &mut App, ui: &mut Ui, set: bool) {
    let blocked = app.model.blocked();
    let mut change = None;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if set {
                let remove = Button::new("Remove").icon(icons::TRASH).blocked(blocked);
                if ui.add(remove).clicked() {
                    change = Some(PinChange::Remove);
                }
                if ui.add(Button::new("Change").blocked(blocked)).clicked() {
                    change = Some(PinChange::Change);
                }
            } else if ui
                .add(Button::new("Set a PIN").icon(icons::LOCK).blocked(blocked))
                .clicked()
            {
                change = Some(PinChange::Set);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (glyph, word, tone) = match (set, app.model.is_locked()) {
                    (false, _) => (icons::LOCK_OPEN, "Not set", Tone::Plain),
                    (true, true) => (icons::LOCK, "Set, locked", Tone::Good),
                    (true, false) => (icons::LOCK_OPEN, "Set, unlocked", Tone::Accent),
                };
                kit::badge(ui, glyph, word, tone);
            });
        });
    });
    if !set {
        kit::note(
            ui,
            "Recommended only if your agents run commands without asking you: they could then \
             use murmur to allow their own messages or write as you.",
        );
    }
    kit::note(
        ui,
        "With a PIN, sending as you, allowing messages and changing settings ask for it once. \
         The window locks again after 10 minutes without input, or with Ctrl+L. Notifications \
         can then no longer allow a message.",
    );
    if let Some(change) = change {
        app.overlay = Some(Overlay::Pin(PinPrompt::edit(change)));
    }
}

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
