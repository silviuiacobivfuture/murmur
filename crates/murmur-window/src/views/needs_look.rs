//! In the Inbox, among what murmur needs: what does not go on by itself. Each
//! line leads to where it is solved.

use eframe::egui::{Align, Id, Layout, Ui};
use murmur_core::{Address, Label, Recipient};
use murmur_proto::{EndedRequest, EntryId, Role, RoleEnd, Status, TaskInfo};

use super::{guide, home, home_rows, own, starts, tasks};
use crate::{
    app::{App, View},
    board::Group,
    icons,
    kit::{self, Button, Row},
    look, names, people,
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
    /// The password and the machines of the Human.
    Password,
    Agent(Address),
    /// Seen, and not shown any more.
    Seen(EntryId),
}

struct Line {
    glyph: &'static str,
    title: String,
    about: String,
    to: To,
}

/// The most urgent first.
fn lines(app: &App, status: &Status) -> Vec<Line> {
    let has_guide = guide::is_on_home(app);
    let versions = status.versions.as_ref();
    let mut lines = Vec::new();
    lines.extend(
        own::problems(status)
            .into_iter()
            .map(|(title, about)| Line {
                glyph: icons::LOCK,
                title,
                about,
                to: To::Password,
            }),
    );
    lines.extend(stopped(app, status));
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
    // Until then the list in the Inbox says it.
    let lacks = people::lacks(status).filter(|_| !has_guide);
    if let Some((lacks, room)) = lacks.zip(status.room.as_ref()) {
        lines.push(Line {
            glyph: icons::CROWN,
            title: format!("{room} is not ready"),
            about: format!("It needs {lacks}."),
            to: To::Room,
        });
    }
    lines.extend(ended(app));
    lines
}

/// Agents that do not work any more, and why.
fn stopped(app: &App, status: &Status) -> Vec<Line> {
    let agents = status.machines.iter().flat_map(|machine| {
        let agents = machine.agents.iter();
        agents.filter_map(move |agent| {
            let stopped = look::stopped(machine, agent)?;
            Some((names::address(machine, agent), stopped))
        })
    });
    let line = |(who, stopped): (Address, look::Stopped)| {
        let title = app.model.words(&who);
        Line {
            glyph: stopped.look.icon,
            title: format!("{title}: {}", stopped.look.word.to_lowercase()),
            about: stopped.about.into(),
            to: To::Agent(who),
        }
    };
    agents.map(line).collect()
}

/// Requests to move a role that ended, and how.
fn ended(app: &App) -> Vec<Line> {
    let line = |one: EndedRequest| {
        let what = match one.role {
            Role::Main => format!("{} is not the main machine", one.to),
            Role::Lead => format!("New leads do not start on {}", one.to),
        };
        let why = match one.how {
            RoleEnd::Done => "It is done.",
            RoleEnd::Failed => "You accepted it, but that machine did not take over. Ask again.",
            RoleEnd::Expired => "Nobody answered the request in time. Ask again if you want it.",
            RoleEnd::Withdrawn => "The request was withdrawn, or a machine went away.",
            RoleEnd::Overtaken => "It was moved in another way.",
        };
        Line {
            glyph: icons::ARROWS_LEFT_RIGHT,
            title: what,
            about: why.into(),
            to: To::Seen(one.id),
        }
    };
    app.ended_requests().into_iter().map(line).collect()
}

/// Somebody else asks for an agent on a machine of this Human. The answer is in Agents.
fn wished(status: &Status) -> Vec<Line> {
    let all = starts::wishes(&status.machines).into_iter();
    let line = |(by, machine)| Line {
        glyph: icons::HAND_PALM,
        title: format!("{by} asks for an agent"),
        about: format!("On {machine}"),
        to: To::Agents,
    };
    all.map(line).collect()
}

/// Tasks that do not go on.
fn stuck(app: &App) -> Vec<TaskInfo> {
    let tasks = app.tasks().iter();
    let stuck = tasks.filter(|task| Group::of(task) == Group::Stuck);
    stuck.cloned().collect()
}

pub fn has_wishes(app: &App) -> bool {
    let status = app.model.status.as_deref();
    status.is_some_and(|status| !wished(status).is_empty())
}

pub fn has_any(app: &App) -> bool {
    let status = app.model.status.as_deref();
    let is_stuck = |task: &TaskInfo| Group::of(task) == Group::Stuck;
    status.is_some_and(|status| !lines(app, status).is_empty()) || app.tasks().iter().any(is_stuck)
}

pub fn wishes(app: &mut App, ui: &mut Ui) {
    let wished = app.model.status.as_deref().map(wished).unwrap_or_default();
    if !wished.is_empty() {
        home_rows::list(ui, |ui| draw(app, ui, &wished));
        ui.add_space(home::AFTER);
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let (stuck, lines) = (stuck(app), lines(app, &status));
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
        draw(app, ui, &lines);
    });
    ui.add_space(home::AFTER);
}

fn draw(app: &mut App, ui: &mut Ui, lines: &[Line]) {
    for one in lines {
        if !line(ui, one) {
            continue;
        }
        match &one.to {
            To::Machine(name) => app.open_machine(name),
            To::Agent(who) => app.open(Recipient::Agent(who.clone())),
            To::Seen(id) => app.see_ended(*id),
            To::Agents => app.go(View::Agents),
            To::Password => app.open_password(ui.ctx()),
            To::Room => app.open_section(ui.ctx(), "state"),
        }
    }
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
        let words = |ui: &mut Ui| {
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
        };
        kit::right(ui, |ui| {
            if matches!(line.to, To::Seen(_)) {
                kit::faint(ui, "Mark as read");
            }
            ui.with_layout(Layout::top_down(Align::Min), words);
        });
    });
    response.clicked()
}
