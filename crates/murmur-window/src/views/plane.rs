//! Plane, where tasks are kept: connecting it step by step. What is connected is
//! in `plane_now`.

use eframe::egui::Ui;
use murmur_proto::PlaneCheck;

use super::{plane_now, plane_steps};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Step, Went, icon_button},
    overlays::{self, Overlay, pin::PinPrompt},
    setup::{self, KEY_STEP, Wish},
    theme,
};

const STEPS: [&str; 5] = [
    "Give murmur an account of its own",
    "Where is your Plane?",
    "Make the account",
    "Make a key",
    "Look at what was found",
];
pub fn show(app: &mut App, ui: &mut Ui) {
    // The PIN was given, or it was not.
    if app.overlay.is_none()
        && let Some(wish) = app.board.setup.wants.take()
        && !app.model.is_locked()
    {
        ask(app, wish);
    }
    let plane = app.model.status.as_ref().and_then(|s| s.plane.clone());
    let plane = plane.filter(|_| !app.board.setup.again && app.board.setup.on.is_none());
    let height = if theme::is_small(ui) { 44.0 } else { 36.0 };
    kit::line(ui, height, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back (Esc)").clicked() {
            match app.board.setup.again && app.board.setup.on.is_none() {
                true => app.board.setup.leave(),
                false => app.go_back(),
            }
        }
        let title = match &app.board.setup.on {
            Some(on) => format!("Key of Plane on {on}"),
            None if plane.is_some() => "Plane".into(),
            None => "Connect Plane".into(),
        };
        kit::text(ui, title, theme::bold(theme::PAGE), None);
    });
    kit::column(ui, "plane", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        match plane {
            Some(plane) => plane_now::show(app, ui, &plane),
            None => guide(app, ui),
        }
    });
}

/// Asks about Plane, after the PIN if that is needed.
pub fn ask(app: &mut App, wish: Wish) {
    if app.model.blocked().is_some() || app.board.setup.busy.is_some() {
        return;
    }
    if app.model.is_locked() {
        app.board.setup.wants = Some(wish);
        app.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
    } else if let Some(question) = app.board.setup.ask(wish) {
        app.ask_plane(wish, question);
    }
}

fn guide(app: &mut App, ui: &mut Ui) {
    if let Some(guest) = app.model.guest() {
        kit::note(ui, format!("{guest}. Only they can connect it to Plane."));
        return;
    }
    kit::note(
        ui,
        "Plane is a program for projects that you or your company runs, or its paid cloud. Your \
         agents get their tasks from it, and you see them here and in Plane. The setup \
         takes about ten minutes.",
    );
    if let Some(on) = &app.board.setup.on {
        kit::note(
            ui,
            format!(
                "The key goes to {on} through the encrypted connection between your machines. \
                 This machine does not keep it."
            ),
        );
    }
    let setup = &app.board.setup;
    let now = setup.step;
    let place = setup::read(&setup.typed).ok();
    let place = place.map(|(address, workspace)| format!("{address}/{workspace}"));
    let went = |index: usize| match index.cmp(&now) {
        std::cmp::Ordering::Less => Went::Done,
        std::cmp::Ordering::Equal if setup.failure.is_some() => Went::Failed,
        std::cmp::Ordering::Equal => Went::Now,
        std::cmp::Ordering::Greater => Went::Later,
    };
    let list: Vec<_> = STEPS
        .iter()
        .enumerate()
        .map(|(index, title)| Step {
            title,
            went: went(index),
            said: place.as_deref().filter(|_| index == 1 && now > 1),
        })
        .collect();
    kit::steps(ui, &list, |ui, index| {
        if index != now {
            return;
        }
        ui.spacing_mut().item_spacing.y = 12.0;
        match index {
            0 => plane_steps::why(ui),
            1 => plane_steps::place_field(app, ui),
            2 => plane_steps::account(app, ui),
            KEY_STEP => plane_steps::key(app, ui),
            _ => plane_steps::found(app, ui),
        }
        if let Some(failure) = &app.board.setup.failure {
            kit::block(ui, |ui| {
                overlays::failure_lines(ui, failure);
            });
        }
        buttons(app, ui, index);
    });
}

fn buttons(app: &mut App, ui: &mut Ui, index: usize) {
    let setup = &app.board.setup;
    let waits = setup.busy.map(|_| "It is on its way");
    let blocked = waits.or(app.model.blocked());
    let wrong = setup::read(&setup.typed).err().map(|wrong| wrong.what);
    let is_busy = setup.busy.is_some();
    let no_key = setup.key.trim().is_empty().then_some("Paste the key first");
    let (word, blocked) = match index {
        1 => ("Go on", wrong.as_deref()),
        KEY_STEP if is_busy => ("Looking", blocked),
        KEY_STEP => ("Look what it opens", blocked.or(no_key)),
        4 => {
            let word = if is_busy { "Connecting" } else { "Connect" };
            (word, blocked.or(lacks(app)))
        }
        _ => ("Go on", None),
    };
    let mut wish = None;
    kit::controls(ui, |ui| {
        let next = ui.add(Button::new(word).primary().blocked(blocked));
        // Its field has the focus in the others.
        if matches!(index, 0 | 2 | 4) && std::mem::take(&mut app.board.setup.is_new) {
            next.request_focus();
        }
        if next.clicked() {
            match index {
                KEY_STEP => wish = Some(Wish::Check),
                4 => wish = Some(Wish::Connect),
                _ => app.board.setup.go(index + 1),
            }
        }
        if index > 0 && ui.add(Button::new("Back").blocked(waits)).clicked() {
            app.board.setup.go(index - 1);
        }
    });
    if let Some(wish) = wish {
        ask(app, wish);
    }
}

pub fn is_own(found: &PlaneCheck) -> bool {
    found.is_own_account || found.is_admin
}

/// What keeps it from being connected.
fn lacks(app: &App) -> Option<&'static str> {
    let setup = &app.board.setup;
    let found = setup.found.as_ref()?;
    if is_own(found) && !setup.is_sure {
        return Some("Say above that you want this account");
    }
    let is_useless = !found.projects.iter().any(|project| project.writes);
    is_useless.then_some("The key opens no project where agents could work")
}

pub fn in_words(names: &[String]) -> String {
    match names {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        names => names.concat(),
    }
}

pub fn sentence(words: &str) -> String {
    let words = crate::text::clean(words);
    let words = words.trim().trim_end_matches('.');
    let mut letters = words.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}

/// Which machines get the key: the main one and those that stand in for it.
pub fn key_machines(app: &App) -> Vec<String> {
    let Some(status) = &app.model.status else {
        return Vec::new();
    };
    if let Some(on) = &app.board.setup.on {
        return vec![on.to_string()];
    }
    let own = status.machines.iter().find(|machine| machine.is_this);
    let main = status
        .roles
        .main
        .as_ref()
        .map(|main| main.machine.to_string());
    let main = main.or(own.map(|machine| machine.name.to_string()));
    let mut all: Vec<String> = main.into_iter().collect();
    for next in &status.roles.order {
        let next = next.to_string();
        if !all.contains(&next) {
            all.push(next);
        }
    }
    all
}
