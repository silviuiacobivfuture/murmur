//! On Home, below what waits for the Human: what does not go on by itself. Each
//! line leads to where it is solved.

use eframe::egui::{Align, Id, Layout, Ui};
use murmur_core::Label;
use murmur_proto::Status;

use super::{guide, home, home_rows, starts, tasks};
use crate::{
    app::{App, View},
    board::Group,
    icons,
    kit::{self, Button, Row},
    people,
    text::{self, one_line, plural},
    theme::{self, Tone},
};

/// Tasks that are shown at first.
const MAX_TASKS: usize = 5;

/// Where a line leads.
enum To {
    Machine(Label),
    Agents,
    Room,
}

struct Line {
    glyph: &'static str,
    title: String,
    about: String,
    to: To,
}

fn lines(status: &Status, has_guide: bool) -> Vec<Line> {
    let versions = status.versions.as_ref();
    let mut lines = Vec::new();
    // The answer is given there.
    for (by, machine) in starts::wishes(&status.machines) {
        lines.push(Line {
            glyph: icons::HAND_PALM,
            title: format!("{by} asks for an agent"),
            about: format!("On {machine}"),
            to: To::Agents,
        });
    }
    for machine in status.machines.iter().filter(|machine| !machine.online) {
        let known = versions.and_then(|versions| {
            let mut all = versions.machines.iter();
            all.find(|one| one.machine == machine.name)
        });
        let since = known.map(|one| one.since).filter(|since| *since > 0);
        let mut about = Vec::new();
        about.extend(since.map(|at| format!("Since {}", text::span(at, text::now()))));
        if machine.queued > 0 {
            let waits = plural(machine.queued as u64, "message waits", "messages wait");
            about.push(format!("{waits} for it"));
        }
        lines.push(Line {
            glyph: icons::WIFI_SLASH,
            title: format!("{} is offline", machine.name),
            about: about.join(" · "),
            to: To::Machine(machine.name.clone()),
        });
    }
    // Until the Human put them off, they have a card of their own.
    let late = versions.filter(|versions| versions.later);
    if let Some(versions) = late {
        let old = versions.machines.iter();
        for one in old.filter(|one| !one.is_newest && one.online) {
            let has = one.version.as_deref().unwrap_or("0.1.1 or older");
            let (has, newest) = (one_line(has, 40), one_line(&versions.target, 40));
            lines.push(Line {
                glyph: icons::DOWNLOAD_SIMPLE,
                title: format!("{} has an old murmur", one.machine),
                about: format!("It has {has}, the newest is {newest}"),
                to: To::Machine(one.machine.clone()),
            });
        }
    }
    // Until then the list on Home says it.
    let lacks = people::lacks(status).filter(|_| !has_guide);
    if let Some((lacks, room)) = lacks.zip(status.room.as_ref()) {
        lines.push(Line {
            glyph: icons::CROWN,
            title: format!("{room} is not ready"),
            about: format!("It needs {lacks}."),
            to: To::Room,
        });
    }
    lines
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let stuck = app.tasks().iter();
    let stuck: Vec<_> = stuck
        .filter(|task| Group::of(task) == Group::Stuck)
        .cloned()
        .collect();
    let lines = lines(&status, guide::is_on_home(app));
    if stuck.is_empty() && lines.is_empty() {
        return;
    }
    kit::section_title(ui, "Needs a look", |ui| {
        if stuck.len() > MAX_TASKS {
            let word = format!("All {}", stuck.len());
            let name = format!("{word} tasks that do not go on");
            let all = Button::new(&word).named(&name).small();
            if ui.add(all).clicked() {
                app.board.listed = crate::board::Listed::Only(Group::Stuck);
                app.board.project = None;
                app.go(View::Tasks);
            }
        }
    });
    home_rows::list(ui, |ui| {
        for task in stuck.iter().take(MAX_TASKS) {
            tasks::line(app, ui, &app.here(), task);
        }
        for one in &lines {
            if !line(ui, one) {
                continue;
            }
            match &one.to {
                To::Machine(name) => app.open_machine(name),
                To::Agents => app.go(View::Agents),
                To::Room => app.open_section(ui.ctx(), "state"),
            }
        }
    });
    ui.add_space(home::AFTER);
}

fn line(ui: &mut Ui, line: &Line) -> bool {
    let row = Row {
        id: Id::unique(("needs a look", &line.title)),
        height: 52.0,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{}, {}", line.title, line.about),
    };
    let response = kit::row(ui, &row, |ui| {
        kit::icon(ui, line.glyph, theme::ICON_LIST, Tone::Warn);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let height = if line.about.is_empty() { 18.0 } else { 38.0 };
            ui.add_space((ui.available_height() - height) / 2.0);
            kit::line(ui, 18.0, |ui| {
                kit::text(ui, &line.title, theme::medium(theme::BODY), None);
            });
            if !line.about.is_empty() {
                kit::line(ui, 18.0, |ui| {
                    let font = theme::regular(theme::SMALL);
                    kit::text(ui, &line.about, font, Some(Tone::Plain));
                });
            }
        });
    });
    response.clicked()
}
