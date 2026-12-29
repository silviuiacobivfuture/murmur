//! Tasks, which are kept in Plane: the list, a line for each of them, and the
//! cards about them on Home. One task is in `task`.

use eframe::egui::{Align, Id, Label, Layout, Ui, text::LayoutJob};
use murmur_core::Address;
use murmur_proto::{Request, TaskAsk, TaskInfo, TaskState, TaskWish};

use super::{home, home_rows};
use crate::{
    action::Action,
    app::{App, View},
    board::{self, Group, Listed, by_group},
    icons,
    kit::{self, Button, Row, Select, icon_button_if},
    look::Look,
    overlays::{self, Overlay, task::TaskSheet},
    text::{self, one_line, plural},
    theme::{self, Palette, Tone},
};

/// On Home.
const MAX_HOME: usize = 5;

pub fn state(state: TaskState) -> Look {
    let (icon, tone) = match state {
        TaskState::Later => (icons::CLOCK, Tone::Plain),
        TaskState::ToDo => (icons::CIRCLE_DASHED, Tone::Plain),
        TaskState::InWork => (icons::LIGHTNING, Tone::Accent),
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
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let is_on = status.plane.is_some() && !app.task_teams().is_empty();
    let count = status.tasks.len();
    let about = match is_on {
        true => format!("{count} open"),
        false => String::new(),
    };
    let small = theme::is_small(ui);
    super::header(app, ui, "Tasks", &about, |app, ui| {
        if is_on {
            let new = Button::new("New task").icon(icons::PLUS);
            new_task(app, ui, if small { new.icon_only() } else { new });
        }
    });
    super::parts(app, ui, false);
    if is_on && (count > 0 || app.board.listed != Listed::Open) {
        filters(app, ui);
    }
    if let Some(problem) = status
        .plane
        .as_ref()
        .and_then(|plane| plane.problem.as_ref())
    {
        kit::notice(ui, Palette::of(ui).bad, |ui| {
            let title = "Plane does not answer. This list may be old";
            kit::text(ui, title, theme::bold(theme::BODY), None);
            overlays::failure_lines(ui, problem);
        });
    }
    let team = app.board.team.clone();
    let is_listed = |task: &&TaskInfo| {
        let is_group = match app.board.listed {
            Listed::Only(group) => Group::of(task) == group,
            Listed::Open | Listed::Closed => true,
        };
        is_group && team.as_ref().is_none_or(|team| task.team == *team)
    };
    let closed = app.board.closed.as_ref();
    let all = match app.board.listed {
        Listed::Closed => closed.map_or(&[][..], |(tasks, _)| tasks),
        _ => &status.tasks[..],
    };
    let listed: Vec<_> = all.iter().filter(is_listed).cloned().collect();
    if app.board.listed == Listed::Closed
        && let Some((_, Some(failure))) = closed
    {
        overlays::failure_lines(ui, failure);
    }
    if listed.is_empty() {
        return none(app, ui, is_on, count);
    }
    kit::column(ui, "tasks", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        for (group, tasks) in by_group(&listed) {
            let title = format!("{} ({})", group.name(), tasks.len());
            home::part(ui, &title, |_| {});
            home_rows::list(ui, |ui| {
                for task in &tasks {
                    line(app, ui, &app.here(), task);
                }
            });
            ui.add_space(home::AFTER);
        }
    });
}

fn new_task(app: &mut App, ui: &mut Ui, button: Button<'_>) {
    if ui
        .add(button.primary().blocked(app.model.blocked()))
        .clicked()
    {
        app.overlay = Some(Overlay::Task(Box::new(TaskSheet::new_task(&app.here()))));
    }
}

/// What the list says without any task, and the one thing to do then.
fn none(app: &mut App, ui: &mut Ui, is_on: bool, count: usize) {
    let is_filtered = app.board.listed != Listed::Open || app.board.team.is_some();
    let below = |ui: &mut Ui, contents: &mut dyn FnMut(&mut Ui)| {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| contents(ui));
    };
    if app.model.status.as_ref().is_none_or(|s| s.plane.is_none()) {
        kit::empty(
            ui,
            icons::CHECK_SQUARE,
            "Tasks are off",
            "With tasks, you write what you want, and your agents share the work. The list is \
             kept in Plane, a program for projects that you or your company runs.",
        );
        below(ui, &mut |ui| {
            if ui.add(Button::new("Connect Plane").primary()).clicked() {
                app.go(View::Plane);
            }
        });
    } else if !is_on {
        kit::empty(
            ui,
            icons::USERS_THREE,
            "No team works with tasks yet",
            "Turn tasks on for a team, and choose its project.",
        );
        below(ui, &mut |ui| {
            if ui.add(Button::new("Open teams").primary()).clicked() {
                app.go(View::Teams);
            }
        });
    } else if app.board.listed == Listed::Closed && app.board.closed.is_none() {
        kit::loading(ui, "Loading tasks");
    } else if is_filtered && (count > 0 || app.board.listed != Listed::Open) {
        kit::empty(
            ui,
            icons::CHECK_SQUARE,
            "No such tasks",
            "No task fits what you chose above.",
        );
        below(ui, &mut |ui| {
            if ui.add(Button::new("Show all")).clicked() {
                (app.board.listed, app.board.team) = (Listed::Open, None);
            }
        });
    } else {
        kit::empty(
            ui,
            icons::CHECK_SQUARE,
            "No open tasks",
            "Write what you want to have. The lead gives it to an agent.",
        );
        below(ui, &mut |ui| new_task(app, ui, Button::new("New task")));
    }
}

fn filters(app: &mut App, ui: &mut Ui) {
    let small = theme::is_small(ui);
    let width = if small { 160.0 } else { 176.0 };
    let mut listed = vec![(Listed::Open, "All open", "What needs you first".to_owned())];
    for (group, tasks) in by_group(app.tasks()) {
        let count = plural(tasks.len() as u64, "task", "tasks");
        listed.push((Listed::Only(group), group.name(), count));
    }
    listed.push((Listed::Closed, "Finished", "Done and cancelled".into()));
    let teams: Vec<_> = app.task_teams().into_iter().map(|team| team.name).collect();
    kit::controls(ui, |ui| {
        let now = listed.iter().position(|(one, ..)| *one == app.board.listed);
        let word = listed[now.unwrap_or(0)].1;
        let options: Vec<_> = listed
            .iter()
            .map(|(_, name, about)| ((*name).to_owned(), about.clone()))
            .collect();
        let select = |id, name, word| Select {
            id,
            name,
            word,
            width,
            blocked: None,
        };
        let name = format!("Which tasks: {word}");
        if let Some(chosen) = select("tasks-group", &name, word).show(ui, &options, now) {
            app.board.listed = listed[chosen].0;
            if app.board.listed == Listed::Closed {
                app.read_closed();
            }
        }
        if teams.len() > 1 {
            let mut options = vec![("All teams".to_owned(), String::new())];
            options.extend(teams.iter().map(|team| (format!("@{team}"), String::new())));
            let now = teams
                .iter()
                .position(|team| Some(team) == app.board.team.as_ref());
            let now = now.map_or(0, |place| place + 1);
            let word = &options[now].0;
            let name = format!("Team: {word}");
            if let Some(chosen) = select("tasks-team", &name, word).show(ui, &options, Some(now)) {
                app.board.team = chosen.checked_sub(1).map(|place| teams[place].clone());
            }
        }
        if !small {
            kit::right(ui, |ui| age(app, ui));
        }
    });
    if small {
        kit::controls(ui, |ui| kit::right(ui, |ui| age(app, ui)));
    }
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
    let seen = plane.at.map(|at| text::when(at, text::now()));
    kit::faint(
        ui,
        seen.map_or("Not read yet".into(), |seen| format!("Plane: {seen}")),
    );
    if plane.unsent > 0 {
        let changes = plural(plane.unsent as u64, "change", "changes");
        kit::badge(
            ui,
            icons::CLOCK,
            &format!("{changes} not in Plane yet"),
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
        format!("@{}", task.team),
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

/// On Home, below what waits for the Human, which has cards of its own.
pub fn part(app: &mut App, ui: &mut Ui) {
    let groups = by_group(app.tasks());
    let all: Vec<_> = groups.into_iter().flat_map(|(_, tasks)| tasks).collect();
    if all.is_empty() {
        return;
    }
    home::part(ui, "Tasks", |ui| {
        let word = format!("All {}", all.len());
        let name = format!("{word} tasks");
        if ui
            .add(Button::new(&word).named(&name).bare().small())
            .clicked()
        {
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
        TaskWish::Finish => format!("Is “{title}” finished?"),
        TaskWish::Refused => format!("Plane did not take your change of “{title}”"),
    }
}
