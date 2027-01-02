//! How this window, this machine and new rooms work, in tabs. What belongs to one room is
//! on its page, see `room_page.rs`, and what belongs to a machine in `machines.rs`.

mod places;

use eframe::egui::{Align, Context, Id, Key, Layout, Ui, vec2};
use murmur_proto::{ContextOf, Status};

use self::places::{TABS, find, tab_of};
use super::on_screen;
use crate::{
    action::show_path,
    app::{App, View},
    icons,
    kit::{self, Button, Field, Row, part, row, segmented},
    overlays::{
        Overlay,
        afar::{AfarEdit, What},
        files::FilePicker,
    },
    prefs::{At, Look},
    text,
    theme::{self, Tone},
};

const NAME: &str = "settings";
/// How wide the field is beside the title.
const SEARCH: f32 = 320.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let is_narrow = theme::is_narrow(ui.ctx());
    super::header(app, ui, "Settings", "", |app, ui| {
        if !is_narrow {
            let size = vec2(SEARCH, ui.available_height());
            let from_left = Layout::left_to_right(Align::Center);
            ui.allocate_ui_with_layout(size, from_left, |ui| search(app, ui));
        }
    });
    if is_narrow {
        search(app, ui);
        ui.add_space(8.0);
    }
    let wanted: String = ui.data(|data| data.get_temp(typed())).unwrap_or_default();
    if !wanted.trim().is_empty() {
        results(ui, &wanted);
        return;
    }
    let tabs = TABS.map(|(id, glyph, title)| kit::Part {
        id,
        glyph,
        title,
        folded: None,
    });
    kit::tabs(ui, NAME, &tabs, tab_of, |ui, tab| {
        ui.spacing_mut().item_spacing.y = 8.0;
        contents(app, ui, &status, tab);
    });
}

fn typed() -> Id {
    Id::unique("searched setting")
}

/// The field that finds a setting by its name.
pub fn field() -> Id {
    Id::unique(("field", "setting"))
}

/// Takes out what was typed there. Returns whether there was something.
pub fn clear(ctx: &Context) -> bool {
    let typed: Option<String> = ctx.data_mut(|data| data.remove_temp(typed()));
    typed.is_some_and(|typed| !typed.is_empty())
}

/// Shows this part as soon as the settings are open.
pub fn open_at(ctx: &Context, part: &'static str) {
    ctx.data_mut(|data| data.remove_temp::<String>(typed()));
    kit::go_to(ctx, NAME, part);
    ctx.request_repaint();
}

fn search(app: &mut App, ui: &mut Ui) {
    let mut wanted: String = ui.data(|data| data.get_temp(typed())).unwrap_or_default();
    let icon = icons::MAGNIFYING_GLASS;
    let response = Field::new("setting", "Find a setting")
        .icon(icon)
        .show(ui, &mut wanted);
    app.asked.searches(ui, &response, wanted.chars().count());
    ui.data_mut(|data| data.insert_temp(typed(), wanted));
}

fn results(ui: &mut Ui, wanted: &str) {
    let found = find(wanted);
    if found.is_empty() {
        kit::note(ui, "No setting has these words. Try a shorter word.");
        return;
    }
    // Enter in the field opens the first.
    let enters = ui.input(|input| input.key_pressed(Key::Enter));
    let mut chosen = None;
    kit::column(ui, "found settings", theme::WIDEST, |ui| {
        for (index, place) in found.iter().enumerate() {
            let tab = tab_of(place.part).map_or("", |tab| TABS[tab].2);
            let line = Row {
                id: Id::unique(("found setting", index)),
                height: theme::pressable(ui, 44.0),
                selected: false,
                bleed: 8.0,
                name: &format!("{}, in {tab}", place.title),
            };
            let pressed = row(ui, &line, |ui| {
                kit::text(ui, place.title.as_str(), theme::medium(theme::BODY), None);
                kit::faint(ui, tab);
            });
            if pressed.clicked() || (enters && index == 0) {
                chosen = Some(place.part);
            }
        }
    });
    if let Some(part) = chosen {
        open_at(ui.ctx(), part);
    }
}

fn contents(app: &mut App, ui: &mut Ui, status: &Status, tab: &str) {
    let own = app.this_machine_name();
    match tab {
        "general" => {
            let about = "What is done, and what is left until your room works.";
            part(ui, "guide", "First steps", about, |ui| {
                super::guide::setting(app, ui)
            });
            let about =
                format!("For this window on {own} only. How it looks, and where it saves files.");
            part(ui, "window", "This window", &about, |ui| {
                window(app, ui);
                letters(app, ui);
            });
        }
        "notifications" => super::news::show(app, ui, status),
        "access" => {
            let about = "One password for all your rooms and machines. A room can have a PIN \
                         besides.";
            part(ui, "password", "Password and machines", about, |ui| {
                super::own::show(app, ui, status);
            });
            let about = "The networks of your machines and rooms. A room is on one of them.";
            part(ui, "nets", "Nets", about, |ui| {
                super::all_nets::show(app, ui);
            });
            let about =
                format!("For {own}. Check on your agents from a phone in the same tailnet.");
            part(ui, "web", "Web page", &about, |ui| {
                super::mobile::show(app, ui, status);
            });
        }
        "agents" => {
            let about = "What each of your agents has to know.";
            part(ui, "texts", "Text for all agents", about, |ui| {
                texts(app, ui)
            });
            let about = "For all of your machines. You can still choose for each agent.";
            part(ui, "starts", "New agents", about, |ui| {
                super::start_windows::show(app, ui, &status.start_windows);
            });
            let about = format!("For {own}: murmur finds the room and agent for your words.");
            part(ui, "router", "Messages without an address", &about, |ui| {
                super::router::show(app, ui);
            });
            let about = "What murmur did and what failed, on all your machines.";
            part(ui, "logs", "The log of murmur", about, |ui| {
                super::log_reading::show(app, ui, !status.log_closed);
            });
            let about = "Changing them changes no room that is there.";
            part(ui, "defaults", "Defaults for new rooms", about, |ui| {
                super::defaults::show(app, ui);
            });
        }
        "tasks" => {
            let about = "For all of your rooms: what your agents work on, in a list that you \
                         see too.";
            part(ui, "plane", "Tasks and Plane", about, |ui| {
                super::updates::plane(app, ui, status);
            });
        }
        _ => {
            let about = format!("For {own}: copy, paste and open murmur from any program.");
            let local = on_screen::of_this_machine(app);
            part(ui, "hotkeys", "Hotkeys", &about, |ui| {
                let mut typed = None;
                on_screen::part_of(app, ui, &local, |ui, now| {
                    super::machine::hotkeys(ui, now, &mut typed)
                });
                let this = app.model.status.iter().flat_map(|now| &now.machines);
                let this = this.into_iter().find(|one| one.is_this);
                if let Some((keys, machine)) = typed.zip(this) {
                    let edit = AfarEdit::new(machine.name.clone(), true, What::Keys(keys));
                    app.overlay = Some(Overlay::Afar(Box::new(edit)));
                }
            });
            let about = format!("The murmur on {own}, and when it starts.");
            part(ui, "version", "Version", &about, |ui| {
                version(app, ui, status)
            });
            let about = format!("For {own}, if it has a poor connection.");
            part(ui, "sending", "Faster sending", &about, |ui| {
                super::sending::show(app, ui, status.fast_sending);
            });
            let about = format!("All that murmur knows on {own}, in one file with a password.");
            part(ui, "backup", "Backup", &about, |ui| {
                super::backup::show(app, ui);
            });
        }
    }
}

fn texts(app: &mut App, ui: &mut Ui) {
    let about = "All of your agents read it, in all of your rooms.";
    let open = super::fields::setting(ui, "How your agents work", about, |ui| {
        ui.add(Button::new("Open the text")).clicked()
    });
    if open {
        app.open_text(ContextOf::Global, None);
    }
}

fn version(app: &mut App, ui: &mut Ui, status: &Status) {
    let about = "You set it on the page of this machine, with the rest of its settings.";
    let open = super::fields::setting(ui, "Start murmur at login", about, |ui| {
        let open = Button::new("Open").named("Open: Start murmur at login");
        ui.add(open).clicked()
    });
    let about = "You set it on the page of this machine too.";
    let program = super::fields::setting(ui, "Program for new agents", about, |ui| {
        let open = Button::new("Open").named("Open: Program for new agents");
        ui.add(open).clicked()
    });
    if open || program {
        app.open_this_machine();
    }
    let about = "How long murmur keeps messages and files. You set it on the page of the room.";
    let keeps = super::fields::setting(ui, "History and files", about, |ui| {
        let open = Button::new("Open").named("Open: History and files");
        ui.add(open).clicked()
    });
    if keeps {
        app.open_section(ui.ctx(), "storage");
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
