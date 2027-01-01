//! How this window, this machine and new rooms work. What belongs to one room is on
//! its page, see `room_page.rs`, and what belongs to a machine in `machines.rs`.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{ContextOf, GUIDE, Status};

use crate::{
    action::show_path,
    app::{App, View},
    icons,
    kit::{self, Button, Part, segmented},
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
    kit::sections(ui, "settings", &parts(), |ui, id| {
        ui.spacing_mut().item_spacing.y = 8.0;
        if let Some(about) = about(app, id) {
            kit::details(ui, about);
        }
        contents(app, ui, &status, id);
    });
}

fn parts() -> [Part<'static>; 11] {
    let part = |id, glyph, title, folded: Option<&str>| Part {
        id,
        glyph,
        title,
        folded: folded.map(ToOwned::to_owned),
    };
    let rare = Some("Faster sending, keys of one letter");
    [
        part("guide", icons::CHECKS, GUIDE, None),
        part("password", icons::LOCK, "Password and machines", None),
        part("window", icons::SUN, "This window", None),
        part("popups", icons::BELL_RINGING, "Notifications", None),
        part("web", icons::DEVICE_MOBILE, "Web page", None),
        part("texts", icons::FILE, "Text for all agents", None),
        part("plane", icons::CHECK_SQUARE, "Tasks and Plane", None),
        part(
            "router",
            icons::TREE_STRUCTURE,
            "Messages without an address",
            None,
        ),
        part("defaults", icons::STACK, "Defaults for new rooms", None),
        part("rare", icons::GEAR, "Rarely needed", rare),
        part("version", icons::DOWNLOAD_SIMPLE, "Version", None),
    ]
}

/// What it is about, and for whom it counts.
fn about(app: &App, id: &str) -> Option<String> {
    let own = app.this_machine_name();
    let about = match id {
        "guide" => "What is done, and what is left until your room works.".into(),
        "password" => {
            "One password for all your rooms and machines. A room can have a PIN besides.".into()
        }
        "window" => format!("For this window on {own} only."),
        "popups" => "How murmur tells you that an agent needs you.".into(),
        "web" => {
            format!("For {own}. Check on your agents from a phone in the same tailnet.")
        }
        "texts" => "What each of your agents has to know.".into(),
        "plane" => {
            "For all of your rooms: what your agents work on, in a list that you see too.".into()
        }
        "router" => format!("For {own}: murmur finds the room and agent for your words."),
        "defaults" => "Changing them changes no room that is there.".into(),
        _ => return None,
    };
    Some(about)
}

fn contents(app: &mut App, ui: &mut Ui, status: &Status, id: &str) {
    match id {
        "guide" => super::guide::setting(app, ui),
        "password" => super::own::show(app, ui, status),
        "window" => window(app, ui),
        "popups" => {
            super::popups::show(app, ui, status.popups);
            super::sounds::show(app, ui);
        }
        "web" => super::mobile::show(app, ui, status),
        "texts" => {
            let about = "All of your agents read it, in all of your rooms.";
            let open = super::fields::setting(ui, "How your agents work", about, |ui| {
                ui.add(Button::new("Open the text")).clicked()
            });
            if open {
                app.open_text(ContextOf::Global, None);
            }
        }
        "plane" => super::updates::plane(app, ui, status),
        "router" => super::router::show(app, ui),
        "defaults" => super::defaults::show(app, ui),
        "rare" => {
            super::sending::show(app, ui, status.fast_sending);
            letters(app, ui);
        }
        _ => version(app, ui, status),
    }
}

fn version(app: &mut App, ui: &mut Ui, status: &Status) {
    let about = "You set it on the page of this machine, with the rest of its settings.";
    let open = super::fields::setting(ui, "Start murmur at login", about, |ui| {
        let open = Button::new("Open").named("Open: Start murmur at login");
        ui.add(open).clicked()
    });
    if open {
        app.open_this_machine();
    }
    let version = text::one_line(&status.version, 40);
    let words = format!("murmur {version} on {}", app.this_machine_name());
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if ui.add(Button::new("Machines")).clicked() {
                app.go(View::Machines);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, words, theme::regular(theme::BODY), None);
            });
        });
    });
}

pub fn window(app: &mut App, ui: &mut Ui) {
    kit::controls(ui, |ui| {
        kit::text(ui, "Theme", theme::medium(theme::BODY), None);
        let options = [
            (Look::Dark, "Dark"),
            (Look::Light, "Light"),
            (Look::System, "System"),
        ];
        if let Some(look) = segmented(ui, &options, Some(app.prefs.theme)) {
            app.use_theme(ui.ctx(), look);
        }
    });
    where_it_opens(app, ui);
    kit::controls(ui, |ui| {
        kit::text(ui, "Layout", theme::medium(theme::BODY), None);
        let options = [
            (crate::prefs::Layout::Murmur, "murmur"),
            (crate::prefs::Layout::Herdr, "herdr"),
        ];
        if let Some(layout) = segmented(ui, &options, Some(app.prefs.layout)) {
            app.set_layout(layout);
        }
    });
    kit::details(ui, "herdr shows several agents side by side");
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
            (At::Middle, "In the middle"),
            (At::Edge, "At the right edge"),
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
        let options = [(true, "On"), (false, "Off")];
        if let Some(letters) = segmented(ui, &options, Some(app.prefs.has_letters())) {
            app.prefs.letters = Some(letters);
            app.save_prefs();
        }
    });
    let about = "For this window only. Turn them off if you speak to this machine instead of \
                 typing.";
    kit::note(ui, about);
}
