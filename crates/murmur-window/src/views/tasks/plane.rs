//! What the list says about Plane: a problem, and how fresh it is.

use super::*;

/// How long a list counts as new, in milliseconds.
const FRESH: u64 = 3_600_000;

pub fn plane_problem(ui: &mut Ui, status: &Status) {
    let Some(plane) = &status.plane else { return };
    let Some(problem) = &plane.problem else {
        return;
    };
    let from = match plane.at {
        Some(at) => format!("from {}", text::when(at, text::now())),
        None => "the last that is known".into(),
    };
    kit::block(ui, |ui| {
        let title = format!("Plane does not answer. This is {from}, and changes wait");
        let title = eframe::egui::RichText::new(title).font(theme::bold(theme::BODY));
        ui.add(Label::new(title).wrap());
        overlays::failure_lines(ui, problem);
    });
}

/// How fresh the list is, and the way to look at once. From the right.
pub fn age(app: &mut App, ui: &mut Ui) {
    let Some(plane) = app.model.status.as_ref().and_then(|s| s.plane.clone()) else {
        return;
    };
    let blocked = app.model.blocked();
    if icon_button_if(ui, icons::ARROWS_CLOCKWISE, "Look in Plane now", blocked).clicked() {
        app.act(Action::RefreshTasks, Request::Task(TaskAsk::Refresh));
    }
    // On a phone the space is for the tasks, as long as the list is fresh.
    let is_narrow = theme::is_narrow(ui.ctx());
    let is_fresh = is_narrow
        && plane.problem.is_none()
        && plane
            .at
            .is_some_and(|at| text::now().saturating_sub(at) < FRESH);
    // The problem above says the age as well.
    if !(is_fresh || is_narrow && plane.unsent > 0) {
        let seen = plane.at.map(|at| text::when(at, text::now()));
        let seen = seen.map_or("Not read yet".into(), |seen| format!("Plane: {seen}"));
        kit::faint(ui, seen);
    }
    if plane.unsent > 0 {
        let changes = plural(plane.unsent as u64, "change", "changes");
        kit::badge(
            ui,
            icons::CLOCK,
            &match is_narrow {
                true => format!("{changes} not sent yet"),
                false => format!("{changes} not in Plane yet"),
            },
            Tone::Warn,
        );
    }
}
