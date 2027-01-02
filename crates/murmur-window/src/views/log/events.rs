//! The password for the log, and what is shown of it.

use eframe::egui::{Key, Ui};

use super::{WIDEST, records};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, Select},
    logs::{AROUND, words},
    overlays::failure_lines,
    theme::{self, Tone},
};

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    if !app.logs.is_open {
        return password(app, ui);
    }
    match &app.logs.around {
        Some(around) => {
            let words = format!(
                "What all machines did from {} to {}",
                words::second(around.at.saturating_sub(AROUND)),
                words::second(around.at + AROUND)
            );
            kit::controls(ui, |ui| {
                let back = Button::new("Back to all events").icon(icons::ARROW_LEFT);
                if ui.add(back).clicked() {
                    app.leave_around();
                }
                kit::text(ui, words, theme::medium(theme::BODY), None);
            });
        }
        None => filters(app, ui),
    }
    kit::column(ui, "log events", WIDEST, |ui| records::show(app, ui));
}

fn password(app: &mut App, ui: &mut Ui) {
    let is_opening = app.logs.is_opening();
    ui.set_max_width(480.0_f32.min(ui.available_width()));
    kit::note(
        ui,
        match app.logs.is_over {
            true => {
                "The log was closed, because nobody used it for 15 minutes or because murmur \
                 started again. Enter your password to open it again."
            }
            false => {
                "The log says much about you and your work. So it asks for your murmur password \
                 each time that you open it."
            }
        },
    );
    let field = Field::new("log-password", "Murmur password")
        .secret()
        .show(ui, &mut app.logs.password);
    if std::mem::take(&mut app.logs.focus) {
        field.request_focus();
    }
    if let Some(failure) = &app.logs.failure {
        failure_lines(ui, failure);
    }
    let missing = if is_opening {
        Some("Opening the log")
    } else {
        let is_empty = app.logs.password.is_empty();
        is_empty.then_some("Enter your murmur password first")
    };
    let blocked = app.model.blocked().or(missing);
    let open = Button::new("Open the log").icon(icons::LOCK_OPEN).primary();
    let pressed = ui.add(open.blocked(blocked)).clicked();
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if (pressed || entered) && blocked.is_none() {
        app.unlock_log();
    }
    kit::note(ui, "Machines and Connections need no password.");
}

/// One choice: its name for screen readers, and the options with what they mean.
fn choose(
    ui: &mut Ui,
    (id, name): (&str, &str),
    options: &[(String, String)],
    current: usize,
) -> Option<usize> {
    let word = options.get(current).map_or("", |(word, _)| word.as_str());
    let select = Select {
        id,
        name: &format!("{name}: {word}"),
        word,
        blocked: None,
    };
    select.show(ui, options, Some(current))
}

fn place_of<T: PartialEq>(all: &[T], one: &T) -> usize {
    all.iter().position(|known| known == one).unwrap_or(0)
}

fn filters(app: &mut App, ui: &mut Ui) {
    let filter = app.logs.filter.clone();
    let mut new = filter.clone();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = eframe::egui::vec2(8.0, 8.0);
        let option = |name: &str, about: &str| (name.to_owned(), about.to_owned());

        let names = app.logs.names.iter().chain(&filter.machine).cloned();
        let names: std::collections::BTreeSet<_> = names.collect();
        let machines: Vec<_> = std::iter::once(None)
            .chain(names.into_iter().map(Some))
            .collect();
        let options: Vec<_> = machines
            .iter()
            .map(|one| {
                let name = one.as_ref().map_or("All machines", |name| name.as_str());
                option(name, "")
            })
            .collect();
        let now = place_of(&machines, &filter.machine);
        if let Some(at) = choose(ui, ("log machine", "Machine"), &options, now) {
            new.machine.clone_from(&machines[at]);
        }

        let parts = words::PARTS.map(|(part, _)| Some(part));
        let parts: Vec<_> = std::iter::once(None).chain(parts).collect();
        let options = words::PARTS.map(|(_, name)| option(name, ""));
        let options: Vec<_> = std::iter::once(option("All parts", ""))
            .chain(options)
            .collect();
        if let Some(at) = choose(
            ui,
            ("log part", "Part"),
            &options,
            place_of(&parts, &filter.part),
        ) {
            new.part = parts[at];
        }

        let levels = words::SEVERITIES.map(|(level, ..)| level);
        let options = words::SEVERITIES.map(|(_, name, about)| option(name, about));
        if let Some(at) = choose(
            ui,
            ("log level", "Severity"),
            &options,
            place_of(&levels, &filter.level),
        ) {
            new.level = levels[at];
        }

        let times = words::TIMES.map(|(time, ..)| time);
        let options = words::TIMES.map(|(_, name, about)| option(name, about));
        if let Some(at) = choose(
            ui,
            ("log time", "Time"),
            &options,
            place_of(&times, &filter.time),
        ) {
            new.time = times[at];
        }
    });
    let field = Field::new("log-search", "Search the log").icon(icons::MAGNIFYING_GLASS);
    let field = ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(WIDEST));
        field.show(ui, &mut new.text)
    });
    app.asked.searches(ui, &field.inner, new.text.len());
    let is_typed = new.text != filter.text;
    let is_chosen = (&new.machine, new.part, new.level, new.time)
        != (&filter.machine, filter.part, filter.level, filter.time);
    app.logs.filter = new;
    if is_chosen {
        app.read_log();
    } else if is_typed {
        app.log_typed();
    }
}

/// Why the list is empty.
pub(super) fn nothing(app: &mut App, ui: &mut Ui) {
    let filter = &app.logs.filter;
    let usual = crate::logs::Filter::default();
    if *filter == usual {
        let words = "murmur writes here what it does and what fails. Nothing happened in the \
                     last 24 hours.";
        return kit::empty(ui, icons::CLOCK, "Nothing logged yet", words);
    }
    let words = "Choose another filter or a longer time.";
    kit::empty(ui, icons::MAGNIFYING_GLASS, "No record fits", words);
    ui.vertical_centered(|ui| {
        if ui.add(Button::new("Show everything")).clicked() {
            app.logs.filter = crate::logs::Filter { time: 0, ..usual };
            app.read_log();
        }
    });
}

/// The machines that did not tell all.
pub(super) fn away(app: &mut App, ui: &mut Ui) {
    let away = app.logs.list().machines.iter();
    let away = away.filter_map(|(name, why)| Some((name.clone(), why.clone()?)));
    for (name, why) in away.collect::<Vec<_>>() {
        super::with_icon(ui, (icons::WIFI_SLASH, Tone::Warn), |ui| {
            let title = format!("{name} does not answer");
            kit::text(ui, title, theme::medium(theme::BODY), None);
            let why = crate::text::sentence(crate::text::one_line(&why.why, 300), &[]);
            let only = "Only its warnings and errors are here, which this machine kept.";
            kit::note(ui, format!("{why}. {only}"));
            let button = format!("Why does {name} not answer?");
            if ui.add(Button::new("Why?").small().named(&button)).clicked() {
                app.logs.tab = crate::logs::Tab::Machines;
            }
        });
    }
}
