//! Everything about one agent beside its work: what it does and in which project,
//! what it is busy with, where it runs, and who reaches it.

use eframe::egui::Ui;
use murmur_core::{Address, Recipient};
use murmur_proto::{
    AgentInfo, ApprovalOf, Change, ContextOf, MachineInfo, PlaneProject, ProjectRef, Work, WorkRole,
};

use super::{
    fields::setting, fleet, home, limits, policies, reach, room_agents, starts, subagents, tasks,
};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Select},
    look, overlays, people,
    text::{self, one_line},
    texts::Tab,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, who: &Address) {
    let found = app.model.agent(who);
    let Some((machine, agent)) = found.map(|(m, a)| (m.clone(), a.clone())) else {
        let help = "It appears here again once it is back.";
        return kit::empty(ui, icons::ROBOT, "This agent is not enabled now", help);
    };
    let other = people::other(&machine).map(str::to_owned);
    kit::column(ui, "agent about", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        // What it does now comes first, then what it is for, then what is set for it.
        part(ui, "Now", |ui| now(app, ui, &machine, &agent, who));
        if other.is_none() {
            part(ui, "What it does", |ui| does(app, ui, who));
        }
        part(ui, "How it works", |ui| {
            its_text(app, ui, who, other.as_deref())
        });
        if let Some(seat) = app.seat(&Recipient::Agent(who.clone())) {
            part(ui, "Model and commands", |ui| {
                super::plan::gauges(app, ui, &seat);
                super::tuning::part(app, ui, &seat)
            });
        }
        if other.is_none() {
            part(ui, "Usage", |ui| limits::used::of_agent(app, ui, who));
            part(ui, "Limits", |ui| limits::of_agent(app, ui, &machine, who));
        }
        part(ui, "Where it runs", |ui| {
            place(ui, &machine, &agent);
            ui.add_space(8.0);
            starts::part(app, ui, &machine, &agent);
        });
        part(ui, "Who reaches it", |ui| match &other {
            Some(human) => {
                kit::note(ui, format!("Only {human} decides about it."));
            }
            None => reached(app, ui, &machine, &agent, who),
        });
        ui.add_space(home::AFTER);
    });
}

/// The way to what it has to know.
fn its_text(app: &mut App, ui: &mut Ui, who: &Address, other: Option<&str>) {
    let about = match other {
        Some(human) => format!("Read what {human} shows, or propose a change."),
        None => "What only this agent has to know, and all that it reads at its start.".into(),
    };
    let mut open = None;
    setting(ui, "Its text", &about, |ui| {
        ui.horizontal(|ui| {
            let title = app.model.title(who);
            let name = format!("Open the text for {title}");
            if ui.add(Button::new("Open the text").named(&name)).clicked() {
                open = Some(None);
            }
            if other.is_none() && ui.add(Button::new("What it reads")).clicked() {
                open = Some(Some(Tab::Counts));
            }
        });
    });
    if let Some(tab) = open {
        app.open_text(ContextOf::Agent(who.clone()), tab);
    }
}

fn part(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    kit::section(ui, title, |_| {}, contents);
}

fn fact(ui: &mut Ui, name: &str, value: &str) {
    kit::labelled_in(ui, 96.0, name, |ui| {
        let words = eframe::egui::RichText::new(value).font(theme::regular(theme::BODY));
        ui.add(eframe::egui::Label::new(words).wrap().selectable(true));
    });
}

fn does(app: &mut App, ui: &mut Ui, who: &Address) {
    let work = app.model.work_of(who).cloned();
    let blocked = app.model.blocked();
    let own = work.as_ref().map_or(&[][..], |work| &work.roles);
    let mut names = WorkRole::ALL.map(WorkRole::word);
    if !theme::is_small(ui) {
        // They are put from the right there.
        names.reverse();
    }
    let chosen: Vec<_> = own.iter().map(|role| role.word()).collect();
    let about = "What it does with the tasks of its project.";
    let pressed = setting(ui, "Roles", about, |ui| {
        ui.horizontal(|ui| kit::role_choice(ui, &who.to_string(), &names, &chosen, blocked))
            .inner
    });
    if let Some((name, is_on)) = pressed {
        let is_wanted = |role: &WorkRole| match role.word() == name {
            true => is_on,
            false => own.contains(role),
        };
        let roles = WorkRole::ALL.into_iter().filter(is_wanted).collect();
        app.set_roles(who.clone(), roles);
    }
    if app.model.is_lead(who) {
        setting(
            ui,
            "Project",
            "The lead covers all projects, so it needs none.",
            |_| {},
        );
    } else {
        project(app, ui, who, work.as_ref());
    }
}

/// Those that murmur can write in, and why there is nothing to choose.
fn offered(app: &App) -> Result<Vec<PlaneProject>, String> {
    match app.loaded.projects() {
        None => Err("Asking Plane for the projects".into()),
        Some(Err(failure)) => Err(format!("The projects are not known: {}", failure.message)),
        Some(Ok(all)) => Ok(all.iter().filter(|one| one.writes).cloned().collect()),
    }
}

fn project(app: &mut App, ui: &mut Ui, who: &Address, work: Option<&Work>) {
    let now = work.and_then(|work| work.project.as_deref());
    let status = app.model.status.as_ref();
    if status.is_none_or(|status| status.plane.is_none()) {
        let about = "Plane is not connected, so there are no projects.";
        let connect = setting(ui, "Project", about, |ui| {
            ui.add(Button::new("Connect Plane")).clicked()
        });
        if connect {
            app.go(View::Plane);
        }
        return;
    }
    // The daemon shows them only to the Human.
    if app.model.is_locked() {
        let about = "Your PIN shows the projects of Plane.";
        let unlock = setting(ui, "Project", about, |ui| {
            let button = Button::new("Unlock").icon(icons::LOCK_OPEN);
            let pressed = ui.add(button).clicked();
            if let Some(now) = now {
                kit::note(ui, now);
            }
            pressed
        });
        if unlock {
            app.toggle_lock();
        }
        return;
    }
    let known = app.model.settings().map_or(&[][..], |all| &all.projects);
    let name = known.iter().find(|one| Some(one.key.as_str()) == now);
    let name = name.map(|one| one_line(&one.name, 80));
    let offered = offered(app);
    let about = match (&offered, name) {
        (Err(reason), _) => reason.clone(),
        (_, Some(name)) => name,
        _ => "It gets tasks from its project, and from no other.".into(),
    };
    let fixed = super::room_page::fixed(app);
    let all = offered.as_deref().unwrap_or_default();
    let options = all.iter().map(|one| (one.key.clone(), one.name.clone()));
    let none = ("No project".to_owned(), "It then gets no tasks.".to_owned());
    let options: Vec<_> = std::iter::once(none).chain(options).collect();
    let place = match now {
        None => Some(0),
        Some(key) => all.iter().position(|one| one.key == key).map(|at| at + 1),
    };
    let word = now.unwrap_or("No project");
    let chosen = setting(ui, "Project", &about, |ui| {
        let select = Select {
            id: "project",
            name: &format!("Project of {who}: {word}"),
            word,
            blocked: fixed
                .as_deref()
                .or(offered.as_ref().err().map(String::as_str)),
        };
        select.show(ui, &options, place)
    });
    if let Some(chosen) = chosen.filter(|chosen| Some(*chosen) != place) {
        let project = chosen.checked_sub(1).and_then(|at| all.get(at));
        app.propose(Change::Work {
            agent: who.clone(),
            project: project.map(|one| ProjectRef {
                id: one.id.clone(),
                key: one.key.clone(),
                review: one.review.clone(),
            }),
        });
    }
    if let Some((_, failure)) = app.managing.refusal.as_ref().filter(|(of, _)| of == who) {
        overlays::failure_lines(ui, failure);
    }
}

fn task(app: &mut App, ui: &mut Ui, who: &Address) {
    let Some(task) = room_agents::task_of(app, who).cloned() else {
        setting(ui, "Task", "None now", |_| {});
        return;
    };
    let title = format!("{} {}", task.key, text::plain_line(&task.title, 100));
    let state = tasks::state(task.state).word;
    let open = setting(ui, "Task", &format!("{title} · {state}"), |ui| {
        let name = format!("Open the task {}", task.key);
        ui.add(Button::new("Open").named(&name)).clicked()
    });
    if open {
        app.open_task(ui.ctx(), &app.here(), &task.key);
    }
}

fn now(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo, who: &Address) {
    let activity = text::plain_line(&agent.activity, 200);
    let doing = match activity.is_empty() {
        true => "Nothing to report",
        false => &activity,
    };
    fact(ui, "Doing", doing);
    let state = look::agent_of(machine, agent).word;
    let since = text::lasting(&state, agent.since, text::now());
    fact(ui, "Since", &since);
    if people::other(machine).is_some() {
        return;
    }
    ui.add_space(8.0);
    task(app, ui, who);
    let about = match fleet::subagents(machine, agent) {
        Some(running) => running,
        None if subagents::all(machine, agent).is_empty() => return,
        None => "None work now. Some ended a short time ago.".into(),
    };
    let show = setting(ui, "Subagents", &about, |ui| {
        let name = format!("Show the subagents of {who}");
        ui.add(Button::new("Show").named(&name)).clicked()
    });
    if show {
        app.open_subagent(None);
    }
}

fn place(ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) {
    let online = if machine.online { "online" } else { "offline" };
    fact(ui, "Machine", &format!("{}, {online}", machine.name));
    if !agent.folder.is_empty() {
        fact(ui, "Folder", &one_line(&agent.folder, 200));
    }
}

fn reached(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo, who: &Address) {
    let (policy, why) = reach::of(app, machine, agent, who);
    let sentence = reach::sentence(policy);
    let look = look::policy(policy);
    ui.horizontal_top(|ui| {
        kit::icon(ui, look.icon, theme::ICON_LIST, Tone::Plain);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let words = eframe::egui::RichText::new(sentence).font(theme::medium(theme::BODY));
            ui.add(eframe::egui::Label::new(words).wrap());
            kit::note(ui, why);
        });
    });
    let about = "Counts before what is set for the room and the machine.";
    setting(ui, "Its own setting", about, |ui| {
        policies::own(app, ui, machine, agent);
        policies::waiting(app, ui, machine, Some(&agent.name));
    });
    limits::rules::lines(app, ui, &ApprovalOf::Agent(who.clone()));
}
