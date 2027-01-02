//! What each step of connecting Plane shows and asks for.

use eframe::egui::{
    Align, Key, Label, Layout, OpenUrl, RichText, TextEdit, Ui, Vec2, text::LayoutJob,
};
use murmur_proto::PlaneCheck;

use super::{
    plane::{ask, sentence},
    plane_accounts, plane_now,
};
use crate::{
    app::App,
    herdr::look,
    icons,
    kit::{self, Button, Checked, Select},
    setup::{self, KEY_STEP, Wish},
    text::{one_line, plural},
    theme::{self, Palette, Tone},
};

const KEY_PAGE: &str = "settings/profile/api-tokens";

const SENT: &str = "A task’s title, text and state, the names of your agents without their \
                    machines, and what they say about the result.";
const NOT_SENT: &str = "Messages, questions and what agents do, files, and the names of your \
                        machines, folders and rooms.";

pub fn place_field(app: &mut App, ui: &mut Ui) {
    let setup = &mut app.board.setup;
    let is_empty = setup.typed.trim().is_empty();
    let wrong = setup::read(&setup.typed).err();
    let field = Checked::new("plane address", "The address of any page of it")
        .hint("https://plane.example.com/shop")
        .help(Some(
            "Open your projects in Plane, and copy the address from the browser.",
        ))
        .refused(wrong.as_ref().filter(|_| !is_empty))
        .show(ui, &mut setup.typed);
    if std::mem::take(&mut setup.is_new) {
        field.request_focus();
    }
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if entered && setup::read(&setup.typed).is_ok() {
        setup.go(KEY_STEP);
    }
}

/// One thing to do in Plane, with its number.
fn to_do(ui: &mut Ui, number: usize, title: &str, words: &str, below: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.allocate_ui_with_layout(Vec2::new(16.0, 20.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(16.0);
            let number = format!("{number}.");
            kit::text(ui, number, theme::medium(theme::BODY), Some(Tone::Plain));
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(title).font(theme::medium(theme::BODY));
            ui.add(Label::new(look::lined(title)).wrap());
            kit::note(ui, words);
            ui.add_space(4.0);
            below(ui);
        });
    });
}

pub fn key(app: &mut App, ui: &mut Ui) {
    let Ok((address, _)) = setup::read(&app.board.setup.typed) else {
        return;
    };
    let page = setup::page(&address, KEY_PAGE);
    let mut copied = false;
    to_do(
        ui,
        1,
        "Open the page of your keys in Plane",
        "Sign in there if it asks you to.",
        |ui| {
            // Beside each other they are wider than a phone.
            ui.horizontal_wrapped(|ui| {
                if ui.add(Button::new("Open the keys").tip(&page)).clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(&page));
                }
                let copy = Button::new("Copy its address").icon(icons::COPY);
                if ui.add(copy).clicked() {
                    ui.ctx().copy_text(page.clone());
                    copied = true;
                }
            });
        },
    );
    if copied {
        app.notices.done("Copied the address".into(), None);
    }
    to_do(
        ui,
        2,
        "Press “Add personal access token”",
        "Call it murmur, without an end date. Plane shows the key only once: copy it.",
        |_| {},
    );
    kit::note(ui, PlaneCheck::KEY);
    kit::note(ui, PlaneCheck::SECOND);
    let help = "It is kept encrypted on all your machines, and goes to each one that you add later. It \
                never goes to a machine of somebody else. murmur never shows it again, and no agent \
                gets it.";
    let setup = &mut app.board.setup;
    let field = Checked::new("plane key", "Paste the key here")
        .secret()
        .help(Some(help))
        .show(ui, &mut setup.key);
    if std::mem::take(&mut setup.is_new) {
        field.request_focus();
    }
    // Text fields remember earlier text for undo, which must not include it.
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), field.id) {
        state.clear_undoer();
        TextEdit::store_state(ui.ctx(), field.id, state);
    }
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if entered && !setup.key.trim().is_empty() {
        ask(app, Wish::Check);
    }
}

pub fn found(app: &mut App, ui: &mut Ui) {
    let Some(found) = app.board.setup.found.clone() else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        kit::icon(ui, icons::CHECK_CIRCLE, theme::ICON, Tone::Good);
        kit::text(ui, "The key is that of", theme::regular(theme::BODY), None);
        let name = one_line(&found.account.name, 60);
        kit::text(ui, name, theme::bold(theme::BODY), None);
        if !found.version.is_empty() {
            kit::faint(ui, format!("Plane {}", one_line(&found.version, 20)));
        }
    });
    let is_new = app.board.setup.of.is_none();
    if found.is_admin && is_new {
        kit::note(ui, PlaneCheck::MANAGES);
    }
    for failure in &found.findings {
        warning(ui, |ui| {
            let title = RichText::new(sentence(&failure.message));
            ui.add(Label::new(look::lined(title.font(theme::medium(theme::BODY)))).wrap());
            kit::note(ui, sentence(&failure.why));
            kit::note(ui, format!("What to do: {}.", failure.fix));
        });
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let count = plural(found.projects.len() as u64, "project", "projects");
        kit::text(
            ui,
            format!("It opens {count}"),
            theme::medium(theme::BODY),
            None,
        );
        plane_now::projects(app, ui, &found.projects);
    });
    if is_new {
        name_and_use(app, ui);
    }
    if is_new && !found.people.is_empty() {
        you(app, ui, &found);
    }
    what_is_sent(ui);
}

fn warning(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        kit::icon(ui, icons::WARNING, theme::ICON_LIST, Tone::Warn);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            contents(ui);
        });
    });
}

fn name_and_use(app: &mut App, ui: &mut Ui) {
    let plane = app.model.status.as_ref().and_then(|s| s.plane.as_ref());
    let has_account = plane.is_some_and(|now| now.connection.is_some());
    let setup = &mut app.board.setup;
    let wrong = (!setup.is_name()).then(plane_accounts::no_name);
    let workspace = setup::read(&setup.typed).map(|(_, workspace)| workspace);
    Checked::new("plane name", "What do you call this account?")
        .hint(&workspace.unwrap_or_default())
        .help(Some(
            "Only you see the name. Without one, murmur uses the workspace.",
        ))
        .refused(wrong.as_ref())
        .show(ui, &mut setup.name);
    if has_account {
        let words = "Use it in this room now. The tasks of the room are then those of this account";
        let words = RichText::new(words).font(theme::regular(theme::BODY));
        ui.spacing_mut().interact_size.y = theme::control(ui);
        ui.checkbox(&mut setup.is_switch, words);
    }
}

fn you(app: &mut App, ui: &mut Ui, found: &PlaneCheck) {
    let setup = &mut app.board.setup;
    let mut options: Vec<_> = found
        .people
        .iter()
        .map(|one| (one_line(&one.name, 60), String::new()))
        .collect();
    let about = "Every task there then waits for your yes";
    options.push(("None of them".into(), about.into()));
    let now = found
        .people
        .iter()
        .position(|one| Some(&one.id) == setup.you.as_ref().map(|you| &you.id));
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        kit::controls(ui, |ui| {
            let title = "Who are you there?";
            kit::text(ui, title, theme::medium(theme::BODY), None);
            let word = now.map_or("Choose", |now| &options[now].0);
            let select = Select {
                id: "plane-you",
                name: &format!("Who are you there: {word}"),
                word,
                blocked: None,
            };
            if let Some(chosen) = select.show(ui, &options, now) {
                setup.you = found.people.get(chosen).cloned();
            }
        });
        kit::note(
            ui,
            "Tasks that you write in Plane then start without asking you. Those of others wait \
             for your yes.",
        );
    });
}

pub fn what_is_sent(ui: &mut Ui) {
    let p = Palette::of(ui);
    kit::well(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (before, words) in [("Goes to Plane: ", SENT), ("Never goes there: ", NOT_SENT)] {
            let mut job = LayoutJob::default();
            for (words, font, color) in [
                (before, theme::medium(theme::BODY), p.text),
                (words, theme::regular(theme::BODY), p.soft),
            ] {
                look::lined(RichText::new(words).font(font).color(color)).append_to(
                    &mut job,
                    ui.style(),
                    eframe::egui::FontSelection::Default,
                    Align::Center,
                );
            }
            ui.add(Label::new(job).wrap());
        }
        kit::note(
            ui,
            "Plane is not part of murmur. Everybody in a project can read its tasks, and so \
             can whoever runs the server. murmur does not encrypt them.",
        );
    });
}
