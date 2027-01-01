//! The page of one project: what waits for the Human, its goals, its stages in order,
//! what does not go on, and how it goes. No number is about one agent.

mod checks;
mod goals;
pub mod moves;
mod people;
mod stages;
mod trend;

use eframe::egui::{Id, Ui, vec2};
use murmur_proto::{Preset, ProjectFlow, TaskFlows, Wanted};

pub use self::{checks::show as checks, goals::plan, moves::Lifted, trend::overview};
use super::{locked, tasks};
use crate::{
    app::{App, View},
    board::Part,
    flow, icons,
    kit::{self, Button, Tall},
    overlays, text,
    theme::{self, Tone},
};

/// Of what waits for the Human, until they want to see all.
const MOST_YOURS: usize = 3;
/// Between two parts.
const APART: f32 = 20.0;

pub fn show(app: &mut App, ui: &mut Ui, key: &str) {
    if app.is_open_again(app.board.flows.failure.as_ref()) {
        app.board.flows.failure = None;
        app.board.flows.read_again();
    }
    if locked::show(app, ui) {
        return;
    }
    app.read_flows();
    let Some(flows) = app.board.flows.known.clone() else {
        match app.board.flows.failure.clone() {
            Some(failure) => {
                overlays::failure_lines(ui, &failure);
                again(app, ui);
            }
            None => kit::loading(ui, "Loading the way of work"),
        }
        return;
    };
    let Some(flow) = flows.projects.iter().find(|flow| flow.project == key) else {
        let title = "Nobody works in this project";
        let help = "Give an agent this project. Then you see here how its tasks go on.";
        kit::empty(ui, icons::CHECKS, title, help);
        ui.add_space(4.0);
        ui.vertical_centered(|ui| show_agents(app, ui, true));
        return;
    };
    kit::column(ui, "way", theme::FRAME, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        moves::scroll(app, ui);
        if app.overlay.is_none() {
            app.board.marked = None;
        }
        if let Some(failure) = app.board.flows.failure.clone() {
            let title = "This is what was read last";
            kit::text(ui, title, theme::bold(theme::BODY), None);
            overlays::failure_lines(ui, &failure);
            again(app, ui);
        }
        parts(app, ui, &flows, flow);
    });
}

fn again(app: &mut App, ui: &mut Ui) {
    let is_pressed = kit::controls(ui, |ui| ui.add(Button::new("Try again")).clicked());
    if is_pressed {
        app.board.flows.read_again();
    }
}

fn show_agents(app: &mut App, ui: &mut Ui, is_main: bool) {
    let button = Button::new("Show the agents");
    let button = if is_main { button.primary() } else { button };
    if ui.add(button).clicked() {
        app.open_section(ui.ctx(), "agents");
    }
}

fn parts(app: &mut App, ui: &mut Ui, flows: &TaskFlows, flow: &ProjectFlow) {
    let is_free = flow.rules.preset == Preset::Off;
    if is_free {
        free(app, ui, &flow.project);
    }
    if flow.people.is_empty() {
        kit::controls(ui, |ui| {
            kit::icon(ui, icons::WARNING, theme::ICON_LIST, Tone::Warn);
            kit::note(ui, "No agent works in this project now.");
        });
        show_agents(app, ui, false);
    }
    yours(app, ui, flow);
    goals::list(app, ui, flow);
    if flow::tasks(flow).next().is_none() && flow.goals.is_empty() {
        let help = "Write what you want to have. The lead gives it to an agent.";
        kit::empty(ui, icons::CHECK_SQUARE, "No tasks yet", help);
        let new = Button::new("New task");
        ui.vertical_centered(|ui| tasks::new_task(app, ui, new));
        ui.add_space(APART);
    } else {
        stages::show(app, ui, flows, flow);
    }
    stuck(app, ui, flow);
    if !is_free {
        trend::show(ui, flow);
    }
    people::show(app, ui, flows, flow);
}

fn free(app: &mut App, ui: &mut Ui, key: &str) {
    let about = "murmur checks nothing, reminds nobody and moves no task. You see the tasks as \
                 Plane has them.";
    let is_pressed = super::fields::setting(ui, "Agents work free here", about, |ui| {
        ui.add(Button::new("Choose the checks")).clicked()
    });
    if is_pressed {
        app.show_project(key, Part::Checks);
    }
    ui.add_space(APART);
}

/// Whether a list shows all of what it has. The button turns that.
fn is_whole(app: &App, project: &str, list: &'static str) -> bool {
    app.board.whole.contains(&(project.to_owned(), list))
}

fn turn_whole(app: &mut App, project: &str, list: &'static str) {
    let one = (project.to_owned(), list);
    if !app.board.whole.remove(&one) {
        app.board.whole.insert(one);
    }
}

fn yours(app: &mut App, ui: &mut Ui, flow: &ProjectFlow) {
    let count = flow.for_you.len();
    if count == 0 {
        return;
    }
    let is_open = is_whole(app, &flow.project, "yours");
    let more = match is_open {
        true => "Show fewer".to_owned(),
        false => format!("Show {} more", count.saturating_sub(MOST_YOURS)),
    };
    let mut is_turned = false;
    kit::section_title(ui, &format!("Your turn ({count})"), |ui| {
        is_turned = count > MOST_YOURS && ui.add(Button::new(&more)).clicked();
    });
    if is_turned {
        turn_whole(app, &flow.project, "yours");
    }
    let most = if is_open { count } else { MOST_YOURS };
    for (index, one) in flow.for_you.iter().take(most).enumerate() {
        let (about, go) = flow::wanted(one.what);
        let title = flow::title(app, flow, &one.key);
        let since = text::span(one.since, text::now());
        let about = format!("{} · {about} Since {since}.", one.key);
        let name = format!("{go}: {title}");
        let id = Id::unique(("yours", &flow.project, &one.key, one.what as u8));
        let row = Tall {
            id,
            name: &name,
            glyph: Some((icons::HAND_PALM, Tone::Warn)),
            leads: false,
        };
        let mut is_pressed = false;
        let response = kit::tall_row(ui, &row, |ui| {
            let beside = 118.0;
            let all = ui.available_rect_before_wrap();
            let (words, side) = all.split_left_right_at_x(all.right() - beside);
            ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(words), |ui| {
                kit::two_lines(ui, &title);
                kit::small(ui, &about);
            });
            // One main button for the whole view, which is the first.
            let button = Button::new(go).named(&name);
            let button = if index == 0 { button.primary() } else { button };
            let tall = theme::control(ui).max(36.0);
            let place = eframe::egui::Rect::from_min_size(side.min, vec2(beside, tall));
            let across = eframe::egui::Layout::right_to_left(eframe::egui::Align::Center);
            let place = eframe::egui::UiBuilder::new()
                .max_rect(place)
                .layout(across);
            is_pressed = ui.scope_builder(place, |ui| ui.add(button).clicked()).inner;
        });
        if is_pressed || response.clicked() {
            match one.what {
                Wanted::Answer | Wanted::Message => app.go(View::Home),
                _ => {
                    let room = app.here();
                    app.open_task(ui.ctx(), &room, &one.key);
                }
            }
        }
    }
    ui.add_space(APART);
}

fn stuck(app: &mut App, ui: &mut Ui, flow: &ProjectFlow) {
    if flow.stuck.is_empty() {
        return;
    }
    let title = format!("Does not go on ({})", flow.stuck.len());
    kit::section_title(ui, &title, |_| {});
    for (index, one) in flow.stuck.iter().enumerate() {
        let (reason, help) = flow::stuck(&one.why);
        let title = flow::title(app, flow, &one.key);
        let since = text::span(one.since, text::now());
        let row = Tall {
            id: Id::unique(("stuck", &flow.project, &one.key, index)),
            name: &format!("{title}, {reason}, for {since}"),
            glyph: Some((icons::WARNING, Tone::Bad)),
            leads: true,
        };
        let response = kit::tall_row(ui, &row, |ui| {
            kit::two_lines(ui, &title);
            let p = theme::Palette::of(ui);
            let mut job = eframe::egui::text::LayoutJob::default();
            job.wrap.max_width = ui.available_width();
            let format = eframe::egui::TextFormat::simple;
            let strong = format(theme::medium(theme::SMALL), p.bad);
            let soft = format(theme::regular(theme::SMALL), p.soft);
            job.append(&reason, 0.0, strong);
            job.append(&format!(", for {since}. {help}"), 0.0, soft);
            ui.add(eframe::egui::Label::new(job).selectable(false));
        });
        if response.clicked() {
            let room = app.here();
            app.open_task(ui.ctx(), &room, &one.key);
        }
    }
    ui.add_space(APART);
}
