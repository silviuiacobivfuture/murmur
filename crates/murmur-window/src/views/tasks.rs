//! Tasks, which are kept in Plane: the list, a line for each of them, and the
//! cards about them on Home. One task is in `task`.

use eframe::egui::{Align, Id, Label, Layout, Ui, text::LayoutJob};
use murmur_core::Address;
use murmur_proto::{ProjectInfo, Request, Status, TaskAsk, TaskInfo, TaskState, TaskWish};

use super::{home, home_rows, no_tasks, way};
use crate::{
    action::Action,
    app::{App, View},
    board::{self, Group, Listed, Part, by_group},
    flow, icons,
    kit::{self, Button, Row, Select, icon_button_if},
    look::Look,
    overlays::{self, Overlay, task::TaskSheet},
    text::{self, one_line, plural},
    theme::{self, Palette, Tone},
};

/// On Home.
const MAX_HOME: usize = 5;
/// How long a list counts as new, in milliseconds.
const FRESH: u64 = 3_600_000;

pub fn state(state: TaskState) -> Look {
    let (icon, tone) = match state {
        TaskState::Later => (icons::CLOCK, Tone::Plain),
        TaskState::ToDo => (icons::CIRCLE_DASHED, Tone::Plain),
        TaskState::InWork => (icons::LIGHTNING, Tone::Agent),
        TaskState::Review => (icons::CHECK_SQUARE, Tone::Accent),
        TaskState::Done => (icons::CHECK_CIRCLE, Tone::Good),
        TaskState::Cancelled => (icons::PROHIBIT, Tone::Plain),
    };
    Look {
        icon,
        word: state.word().into(),
        tone,
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    app.tend_board();
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let chosen = app.board.project.clone();
    let chosen = chosen.and_then(|key| app.project(&key).cloned());
    if let Some(project) = chosen.filter(|_| status.plane.is_some()) {
        return one_project(app, ui, &status, &project);
    }
    app.board.project = None;
    let is_on = status.plane.is_some() && !app.task_projects().is_empty();
    let about = match is_on {
        true => format!("{} open", status.tasks.len()),
        false => String::new(),
    };
    super::header(app, ui, "Tasks", &about, |app, ui| {
        if is_on {
            header_button(app, ui);
        }
    });
    if is_on {
        no_tasks::not_ready(app, ui, &status);
        project_tabs(app, ui);
    }
    plane_problem(ui, &status);
    if is_on {
        list(app, ui, &status, None);
    } else {
        no_tasks::none(app, ui, false, 0);
    }
}

fn header_button(app: &mut App, ui: &mut Ui) {
    let new = Button::new("New task").icon(icons::PLUS);
    let is_narrow = theme::is_narrow(ui.ctx());
    new_task(app, ui, if is_narrow { new.icon_only() } else { new });
}

/// The page of one project: its way of work, its tasks or its checks.
fn one_project(app: &mut App, ui: &mut Ui, status: &Status, project: &ProjectInfo) {
    let title = one_line(&project.name, 60);
    let about = format!("{} · {}", project.key, flow::checks_of(project));
    super::header(app, ui, &title, &about, header_button);
    project_tabs(app, ui);
    let parts = [
        (Part::Way, "Way of work"),
        (Part::List, "Tasks"),
        (Part::Checks, "Checks"),
    ];
    kit::controls(ui, |ui| {
        if let Some(part) = kit::segmented(ui, &parts, Some(app.board.part)) {
            app.board.part = part;
        }
        if app.board.part != Part::Checks {
            kit::right(ui, |ui| age(app, ui));
        }
    });
    plane_problem(ui, status);
    match app.board.part {
        Part::Way => way::show(app, ui, &project.key),
        Part::List => list(app, ui, status, Some(&project.key)),
        Part::Checks => way::checks(app, ui, &project.key),
    }
}

/// All tasks, and one page for each project.
fn project_tabs(app: &mut App, ui: &mut Ui) {
    let is_narrow = theme::is_narrow(ui.ctx());
    let projects = app.task_projects().iter().map(|one| {
        let name = match is_narrow {
            true => one.key.clone(),
            false => one_line(&one.name, 30),
        };
        (one.key.clone(), name)
    });
    let mut all = vec![(None, "All tasks".to_owned())];
    all.extend(projects.map(|(key, name)| (Some(key), name)));
    let options = all.iter().enumerate();
    let options: Vec<_> = options.map(|(at, (_, name))| (at, name.as_str())).collect();
    let now = all.iter().position(|(key, _)| *key == app.board.project);
    let chosen = ui
        .push_id("projects", |ui| kit::segmented(ui, &options, now))
        .inner;
    match chosen.map(|at| &all[at].0) {
        Some(Some(key)) => app.show_project(key, Part::Way),
        Some(None) => (app.board.project, app.board.listed) = (None, Listed::Open),
        None => {}
    }
}

fn plane_problem(ui: &mut Ui, status: &Status) {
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

fn list(app: &mut App, ui: &mut Ui, status: &Status, project: Option<&str>) {
    let is_its = |task: &&TaskInfo| project.is_none_or(|key| task.project == key);
    let own: Vec<_> = status.tasks.iter().filter(is_its).cloned().collect();
    if !own.is_empty() || app.board.listed != Listed::Open {
        filters(app, ui, &own, project.is_some());
    }
    let closed = app.board.closed.as_ref();
    let listed: Vec<_> = match app.board.listed {
        Listed::Open => own,
        Listed::Only(group) => {
            let of = own.into_iter().filter(|task| Group::of(task) == group);
            of.collect()
        }
        Listed::Closed => {
            let all = closed.map_or(&[][..], |(tasks, _)| tasks);
            all.iter().filter(is_its).cloned().collect()
        }
    };
    if app.board.listed == Listed::Closed
        && let Some((_, Some(failure))) = closed
    {
        overlays::failure_lines(ui, failure);
    }
    let has_overview = project.is_none() && app.board.listed == Listed::Open;
    if listed.is_empty() && !has_overview {
        return no_tasks::none(app, ui, true, status.tasks.len());
    }
    kit::column(ui, "tasks", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        if has_overview {
            way::overview(app, ui);
        }
        if listed.is_empty() {
            no_tasks::none(app, ui, true, 0);
        }
        for (group, tasks) in by_group(&listed) {
            let title = format!("{} ({})", group.name(), tasks.len());
            kit::section_title(ui, &title, |_| {});
            home_rows::list(ui, |ui| {
                for task in &tasks {
                    line(app, ui, &app.here(), task);
                }
            });
            ui.add_space(home::AFTER);
        }
    });
}

pub fn new_task(app: &mut App, ui: &mut Ui, button: Button<'_>) {
    if ui
        .add(button.primary().blocked(app.model.blocked()))
        .clicked()
    {
        let project = app.board.project.as_ref();
        let project = project.and_then(|key| app.project(key));
        let sheet = TaskSheet::new_in(project.map(|one| one.id.clone()), &app.here());
        app.overlay = Some(Overlay::Task(Box::new(sheet)));
    }
}

fn filters(app: &mut App, ui: &mut Ui, tasks: &[TaskInfo], is_project: bool) {
    let mut listed = vec![(Listed::Open, "All open", "What needs you first".to_owned())];
    for (group, tasks) in by_group(tasks) {
        let count = plural(tasks.len() as u64, "task", "tasks");
        listed.push((Listed::Only(group), group.name(), count));
    }
    listed.push((Listed::Closed, "Finished", "Done and cancelled".into()));
    kit::controls(ui, |ui| {
        let now = listed.iter().position(|(one, ..)| *one == app.board.listed);
        let word = listed[now.unwrap_or(0)].1;
        let options: Vec<_> = listed
            .iter()
            .map(|(_, name, about)| ((*name).to_owned(), about.clone()))
            .collect();
        let name = format!("Which tasks: {word}");
        let select = Select {
            id: "tasks-group",
            name: &name,
            word,
            blocked: None,
        };
        if let Some(chosen) = select.show(ui, &options, now) {
            app.board.listed = listed[chosen].0;
            if app.board.listed == Listed::Closed {
                app.read_closed();
            }
        }
        if !is_project {
            kit::right(ui, |ui| age(app, ui));
        }
    });
}

/// How fresh the list is, and the way to look at once. From the right.
fn age(app: &mut App, ui: &mut Ui) {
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

/// Who has it now: in review whoever reviews it.
fn holder(task: &TaskInfo) -> Option<&Address> {
    let reviewer = task.reviewer.as_ref();
    let reviewer = reviewer.filter(|_| task.state == TaskState::Review);
    reviewer.or(task.worker.as_ref())
}

const LINE: f32 = 18.0;
const PADDING: f32 = 7.0;

/// A line for a task, wherever one is listed. It opens the task.
pub fn line(app: &mut App, ui: &mut Ui, room: &str, task: &TaskInfo) {
    let p = Palette::of(ui);
    let look = state(task.state);
    let mark = board::marked(task);
    let who = holder(task).cloned();
    let title = one_line(&task.title, 100);
    let time = text::when(task.since, text::now());
    let mut about = vec![
        title.clone(),
        task.key.clone(),
        task.project.clone(),
        look.word.to_string(),
    ];
    about.extend(who.as_ref().map(Address::to_string));
    about.extend(mark.as_ref().map(|mark| mark.word.clone()));
    // What fits on one line on a computer has a line for each on a phone.
    let tight = kit::is_tight(ui);
    let taken = theme::ICON_LIST + 10.0 + 80.0;
    let font = theme::medium(theme::BODY);
    let mut job = LayoutJob::simple(title, font, p.text, ui.available_width() - taken);
    job.wrap.max_rows = 2;
    let tall = ui.painter().layout_job(job.clone()).size().y;
    let mut height = tall + LINE + 2.0 * PADDING + 2.0;
    if tight {
        let more = usize::from(who.is_some()) + usize::from(mark.is_some());
        height += more as f32 * (LINE + 4.0);
    }
    let row = Row {
        id: Id::unique(("task", room, &task.key)),
        height: height.max(if theme::is_small(ui) { 52.0 } else { 48.0 }),
        selected: false,
        bleed: kit::PADDING,
        name: &about.join(", "),
    };
    let agent = |app: &App, ui: &mut Ui| {
        if let Some(who) = &who {
            let named = app.named_in(room, who);
            kit::agent_name(ui, &named, theme::regular(theme::SMALL), "");
        }
    };
    let sign = |ui: &mut Ui| match &mark {
        Some(mark) if mark.is_yours => {
            kit::badge(ui, mark.glyph, &mark.word, Tone::Warn).on_hover_text(&mark.about);
        }
        // What it waits for can be long, so it is cut where the line ends.
        Some(mark) => {
            kit::line(ui, LINE, |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                kit::icon(ui, mark.glyph, theme::ICON_SMALL, Tone::Plain);
                let font = theme::medium(theme::SMALL);
                let word = kit::text(ui, &mark.word, font, Some(Tone::Plain));
                word.on_hover_text(&mark.about);
            });
        }
        None => {}
    };
    let response = kit::row(ui, &row, |ui| {
        kit::icon(ui, look.icon, theme::ICON_LIST, look.tone);
        kit::right(ui, |ui| {
            kit::faint(ui, time).on_hover_text(text::exact(task.since));
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = if tight { 2.0 } else { 0.0 };
                ui.add_space(PADDING);
                ui.add(Label::new(job).selectable(false));
                kit::line(ui, LINE, |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    kit::faint(ui, format!("{} · {}", task.key, look.word));
                    if !tight {
                        agent(app, ui);
                        sign(ui);
                    }
                });
                if tight {
                    agent(app, ui);
                    sign(ui);
                }
            });
        });
    });
    if response.clicked() {
        app.open_task(ui.ctx(), room, &task.key);
    }
}

/// On Home, without those that do not go on, which are shown further up.
pub fn part(app: &mut App, ui: &mut Ui) {
    let groups = by_group(app.tasks());
    let groups = groups
        .into_iter()
        .filter(|(group, _)| *group != Group::Stuck);
    let all: Vec<_> = groups.flat_map(|(_, tasks)| tasks).collect();
    if all.is_empty() {
        return;
    }
    kit::section_title(ui, "Tasks", |ui| {
        let word = format!("All {}", app.tasks().len());
        let name = format!("{word} tasks");
        if ui.add(Button::new(&word).named(&name).small()).clicked() {
            app.go(View::Tasks);
        }
    });
    home_rows::list(ui, |ui| {
        for task in all.iter().take(MAX_HOME) {
            line(app, ui, &app.here(), task);
        }
    });
    ui.add_space(home::AFTER);
}

pub fn title(task: &TaskInfo, wish: TaskWish) -> String {
    let title = one_line(&task.title, 80);
    match wish {
        TaskWish::Allow => format!("May your agents do “{title}”?"),
        TaskWish::Finish if task.place.goal => format!("Is the goal “{title}” finished?"),
        TaskWish::Finish => format!("Is “{title}” finished?"),
        TaskWish::Refused => format!("Plane did not take your change of “{title}”"),
    }
}
