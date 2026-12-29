//! Which tasks of Plane a team works on, on its page. Without Plane there is
//! nothing to turn on.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{Change, Finisher, Status, TeamInfo, TeamSettings};

use super::{
    changes,
    team_page::{SELECT, setting},
};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Select, icon_button_if},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status, team: &TeamInfo, now: &TeamSettings) {
    if status.plane.is_none() {
        kit::note(
            ui,
            "Tasks come from Plane, which is not connected. Once it is, this team can work on \
             projects of yours.",
        );
        kit::controls(ui, |ui| {
            if ui.add(Button::new("Connect Plane")).clicked() {
                app.go(View::Plane);
            }
        });
        return;
    }
    let blocked = app.model.blocked();
    let about = match now.tasks {
        true => "On: members take tasks from the projects below",
        false => "Off",
    };
    let turn = if now.tasks { "Turn off" } else { "Turn on" };
    let turned = setting(ui, "Work on tasks", about, |ui| {
        ui.add(Button::new(turn).blocked(blocked)).clicked()
    });
    if turned {
        app.propose(Change::Tasks {
            team: team.name.clone(),
            on: !now.tasks,
        });
    }
    projects(app, ui, team, now);
    if !now.tasks {
        return;
    }
    let about = match now.finisher {
        Finisher::Human => "Each one waits for you",
        Finisher::Reviewer => "Done once a reviewer accepts it",
    };
    let all = [Finisher::Reviewer, Finisher::Human];
    let chosen = setting(ui, "Who finishes a task", about, |ui| {
        let options = [
            ("A reviewer", "Done once a reviewer accepts it."),
            ("You", "Each finished task waits for you."),
        ];
        let options = options.map(|(name, about)| (name.to_owned(), about.to_owned()));
        let select = Select {
            id: "finisher",
            name: "Who finishes a task",
            word: changes::finisher(now.finisher),
            width: SELECT,
            blocked,
        };
        let current = all.iter().position(|one| *one == now.finisher);
        select.show(ui, &options, current)
    });
    if let Some(finisher) = chosen.and_then(|chosen| all.get(chosen)) {
        app.propose(Change::Finisher {
            team: team.name.clone(),
            finisher: *finisher,
        });
    }
    let (about, change) = match now.lead_begins {
        true => ("The lead begins them", "Ask me first"),
        false => ("You are asked before one begins", "Let the lead begin"),
    };
    let changed = setting(ui, "Tasks that others write", about, |ui| {
        ui.add(Button::new(change).blocked(blocked)).clicked()
    });
    if changed {
        app.propose(Change::LeadBegins {
            team: team.name.clone(),
            allowed: !now.lead_begins,
        });
    }
}

fn projects(app: &mut App, ui: &mut Ui, team: &TeamInfo, now: &TeamSettings) {
    let blocked = app.model.blocked();
    let name = team.name.clone();
    for project in &now.projects {
        let mut is_taken = false;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let label = format!("Take {} from this team", project.key);
                is_taken = icon_button_if(ui, icons::TRASH, &label, blocked).clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let key = text::one_line(&project.key, 20);
                    kit::text(ui, key, theme::medium(theme::BODY), None);
                    let name = text::one_line(&project.name, 80);
                    let font = theme::regular(theme::BODY);
                    kit::text(ui, name, font, Some(Tone::Plain));
                    kit::faint(ui, format!("{} open", project.open));
                });
            });
        });
        if is_taken {
            app.propose(Change::Project {
                team: name.clone(),
                project: project.id.clone(),
                key: project.key.clone(),
                on: false,
                review: None,
            });
        }
    }
    let all = app.loaded.projects();
    let is_free = |id: &murmur_proto::PlaneId| !now.projects.iter().any(|one| one.id == *id);
    let free: Vec<_> = match all {
        Some(Ok(all)) => all.iter().filter(|one| is_free(&one.id)).cloned().collect(),
        _ => Vec::new(),
    };
    let reason = match all {
        None => Some("Asking Plane for the projects".to_owned()),
        Some(Err(failure)) => Some(format!("The projects are not known: {}", failure.message)),
        Some(Ok(_)) if free.is_empty() => Some("No other project can be reached".into()),
        Some(Ok(_)) => None,
    };
    let options = free.iter();
    let options: Vec<_> = options
        .map(|one| (one.key.clone(), one.name.clone()))
        .collect();
    let select = Select {
        id: "add project",
        name: "Add project",
        word: "Add project",
        width: SELECT,
        blocked: blocked.or(reason.as_deref()),
    };
    if let Some(chosen) = select.show(ui, &options, None) {
        let project = &free[chosen];
        app.propose(Change::Project {
            team: name,
            project: project.id.clone(),
            key: project.key.clone(),
            on: true,
            review: project.review.clone(),
        });
    }
}
