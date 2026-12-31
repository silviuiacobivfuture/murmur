//! How much passes between the agents of a room without the Human, and how it
//! works on tasks. Whatever lets more pass is shown first, see `App::propose`.

use eframe::egui::Ui;
use murmur_proto::{
    ApprovalOf, Change, Finisher, PlaneInfo, ProjectInfo, RoomSettings, Status, TaskInfo, TaskState,
};

use super::{
    changes,
    fields::{SELECT, approval_menu, setting},
    home_rows, task, tasks,
};
use crate::{
    app::{App, View},
    board::{Group, Listed},
    kit::{self, Button, Select},
    look, setup,
    text::one_line,
    theme,
};

/// Of those that do not go on, for each project.
const MAX_STUCK: usize = 5;

pub fn approvals(app: &mut App, ui: &mut Ui, now: &RoomSettings) {
    kit::card(ui, |ui| {
        let about = now.approval.map_or(
            "Not set: each agent's own setting counts.",
            look::explain_policy,
        );
        setting(ui, "Between agents", about, |ui| {
            let name = "Approvals between the agents of this room";
            let none = ("Not set", "Each agent's own setting counts.");
            approval_menu(
                app,
                ui,
                (name, SELECT),
                now.approval,
                none,
                ApprovalOf::Room,
            );
        });
        let late = now.agents.iter().filter(|one| !one.counts);
        let late: Vec<_> = late.filter(|_| now.approval.is_some()).collect();
        if !late.is_empty() {
            kit::text(
                ui,
                "It does not count yet for:",
                theme::medium(theme::BODY),
                None,
            );
            for one in late {
                include(app, ui, &one.agent);
            }
            kit::note(
                ui,
                "They came after you decided. Until you include them, their own setting counts.",
            );
        }
        kit::note(
            ui,
            "This is only for messages between your agents. More freedom needs your PIN, and you \
             see first what would pass.",
        );
    });
}

fn include(app: &mut App, ui: &mut Ui, agent: &murmur_core::Address) {
    let named = app.model.named_fully(agent);
    let label = format!("Include {agent}");
    let mut pressed = false;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let button = Button::new("Include").named(&label);
            pressed = ui.add(button.blocked(app.model.blocked())).clicked();
            let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
            ui.with_layout(across, |ui| {
                kit::agent_name(ui, &named, theme::regular(theme::BODY), "");
            });
        });
    });
    if pressed {
        app.propose(Change::Include {
            agent: agent.clone(),
            settings: Vec::new(),
        });
    }
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let now = &status.settings;
    let Some(plane) = &status.plane else {
        kit::card(ui, |ui| {
            kit::note(
                ui,
                "Tasks come from Plane, which is not connected. Once it is, your agents can work \
                 on projects of yours.",
            );
            kit::controls(ui, |ui| {
                if ui.add(Button::new("Connect Plane")).clicked() {
                    app.go(View::Plane);
                }
            });
        });
        return;
    };
    kit::card(ui, |ui| settings(app, ui, now));
    for one in &now.projects {
        ui.push_id(&one.key, |ui| project(app, ui, now, plane, one));
    }
    if now.projects.is_empty() {
        kit::card(ui, |ui| {
            kit::note(
                ui,
                "No agent has a project yet. Open an agent and choose one.",
            )
        });
    }
}

fn settings(app: &mut App, ui: &mut Ui, now: &RoomSettings) {
    let fixed = super::room_page::fixed(app);
    let blocked = fixed.as_deref();
    let (about, turn) = match now.tasks {
        true => ("On: agents take tasks from their project", "Turn off"),
        false => ("Off", "Turn on"),
    };
    let turned = setting(ui, "Work on tasks", about, |ui| {
        ui.add(
            Button::new(turn)
                .named(&format!("{turn} tasks"))
                .blocked(blocked),
        )
        .clicked()
    });
    if turned {
        app.propose(Change::RoomTasks { on: !now.tasks });
    }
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
        app.propose(Change::RoomFinisher {
            finisher: *finisher,
        });
    }
    let (about, change) = match now.lead_begins {
        true => ("The lead begins them", "Ask me first"),
        false => ("murmur asks you before one begins", "Let the lead begin"),
    };
    let changed = setting(ui, "Tasks that others write", about, |ui| {
        ui.add(Button::new(change).blocked(blocked)).clicked()
    });
    if changed {
        app.propose(Change::RoomLeadBegins {
            allowed: !now.lead_begins,
        });
    }
}

/// Open ones by their state, such as "Review 1 · In work 3".
fn by_state(tasks: &[TaskInfo]) -> String {
    let states = [
        TaskState::Review,
        TaskState::InWork,
        TaskState::ToDo,
        TaskState::Later,
    ];
    let counted = states.map(|state| (state, tasks.iter().filter(|t| t.state == state).count()));
    let counted = counted.iter().filter(|(_, count)| *count > 0);
    let words: Vec<_> = counted
        .map(|(state, count)| format!("{} {count}", state.word()))
        .collect();
    match words.is_empty() {
        true => "No open tasks".into(),
        false => words.join(" · "),
    }
}

fn project(
    app: &mut App,
    ui: &mut Ui,
    now: &RoomSettings,
    plane: &PlaneInfo,
    project: &ProjectInfo,
) {
    let is_its = |task: &&TaskInfo| task.project == project.key;
    let open: Vec<_> = app.tasks().iter().filter(is_its).cloned().collect();
    let agents = now.agents.iter();
    let agents = agents.filter(|one| one.project.as_ref() == Some(&project.key));
    let names: Vec<_> = agents.map(|one| app.model.words(&one.agent)).collect();
    kit::card(ui, |ui| {
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let page = format!("{}/projects/{}/issues", plane.workspace, project.id.0);
                let page = setup::page(&plane.address, &page);
                task::outside(ui, "Open in Plane", &page);
                let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                ui.with_layout(across, |ui| {
                    let title = format!("{} · {}", project.key, one_line(&project.name, 60));
                    kit::text(ui, title, theme::bold(theme::BODY), None);
                });
            });
        });
        let names = match names.is_empty() {
            true => "none".into(),
            false => names.join(", "),
        };
        kit::note(ui, format!("Agents: {names}"));
        kit::note(ui, by_state(&open));
        let stuck: Vec<_> = open
            .iter()
            .filter(|task| matches!(Group::of(task), Group::Yours | Group::Stuck))
            .collect();
        if !stuck.is_empty() {
            let room = app.here();
            home_rows::list(ui, |ui| {
                for task in stuck.iter().take(MAX_STUCK) {
                    tasks::line(app, ui, &room, task);
                }
            });
        }
        let more = stuck.len().saturating_sub(MAX_STUCK);
        if more > 0 {
            kit::note(ui, format!("And {more} more that do not go on"));
        }
        if !open.is_empty() {
            let name = format!("Show the tasks of {}", project.key);
            let show = Button::new("Show its tasks").named(&name);
            if kit::controls(ui, |ui| ui.add(show)).clicked() {
                app.board.listed = Listed::Open;
                app.board.project = Some(project.key.clone());
                app.go(View::Tasks);
            }
        }
    });
}
