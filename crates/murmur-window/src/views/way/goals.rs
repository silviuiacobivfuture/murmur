//! Goals: results that take several tasks. Their tasks in order, how far they are, and
//! what is still open about them.

use eframe::egui::{Id, Ui, vec2};
use murmur_proto::{FlowGoal, FlowTask, ProjectFlow, Stage, TaskInfo, TaskState};

use super::APART;
use crate::{
    app::App,
    board, flow, icons,
    kit::{self, Tall},
    text::{self, plural},
    theme::{self, Tone},
};

const BAR: f32 = 420.0;

fn far(goal: &FlowGoal) -> (f32, String) {
    let (done, all) = goal.info.place.parts.unwrap_or_default();
    let share = done as f32 / all.max(1) as f32;
    (share, format!("{done} of {all} tasks done"))
}

fn bar(ui: &mut Ui, share: f32) {
    let width = ui.available_width().min(BAR);
    ui.allocate_ui(vec2(width, 5.0), |ui| {
        kit::progress(ui, share, Tone::Accent);
    });
}

fn found<'a>(flow: &'a ProjectFlow, key: &str) -> Option<&'a FlowTask> {
    flow::tasks(flow).find(|task| task.info.key == key)
}

pub fn list(app: &mut App, ui: &mut Ui, flow: &ProjectFlow) {
    if flow.goals.is_empty() {
        return;
    }
    let title = if flow.goals.len() == 1 {
        "Goal"
    } else {
        "Goals"
    };
    kit::section_title(ui, title, |_| {});
    for goal in &flow.goals {
        line(app, ui, flow, goal);
    }
    ui.add_space(APART);
}

fn line(app: &mut App, ui: &mut Ui, flow: &ProjectFlow, goal: &FlowGoal) {
    let info = &goal.info;
    let (share, said) = far(goal);
    let mark = board::marked(info);
    let title = text::plain_line(&info.title, 100);
    let mut name = vec![title.clone(), info.key.clone(), said.clone()];
    name.extend(mark.as_ref().map(|mark| mark.word.clone()));
    let asks = goal.tasks.iter().filter_map(|key| found(flow, key));
    let asks = asks.filter(|task| !task.info.place.questions.is_empty());
    let asks = asks.count();
    let glyph = match goal.stage {
        Stage::Done => (icons::CHECK_CIRCLE, Tone::Good),
        _ => (icons::STACK, Tone::Accent),
    };
    let row = Tall {
        id: Id::unique(("goal", &flow.project, &info.key)),
        name: &name.join(", "),
        glyph: Some(glyph),
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        kit::two_lines(ui, &title);
        bar(ui, share);
        kit::small(ui, format!("{} · {said}", info.key));
        if let Some(mark) = &mark {
            let tone = if mark.is_yours {
                Tone::Warn
            } else {
                Tone::Plain
            };
            kit::sign(ui, mark.glyph, &mark.word, tone).on_hover_text(&mark.about);
        }
        if asks > 0 {
            let tasks = plural(asks as u64, "task waits", "tasks wait");
            let word = format!("{tasks} for an answer");
            kit::sign(ui, icons::HAND_PALM, &word, Tone::Warn);
        }
    });
    if response.clicked() {
        let room = app.here();
        app.open_task(ui.ctx(), &room, &info.key);
    }
}

/// Each after those that it waits for. What is done comes first.
fn in_order(tasks: Vec<&FlowTask>) -> Vec<&FlowTask> {
    let mut left = tasks;
    let mut sorted = Vec::new();
    while !left.is_empty() {
        let is_free = |task: &&FlowTask| {
            let mut after = task.info.place.after.iter();
            !after.any(|key| left.iter().any(|other| other.info.key == *key))
        };
        let next = left.iter().position(is_free).unwrap_or(0);
        sorted.push(left.remove(next));
    }
    let is_done = |task: &&FlowTask| task.info.state == TaskState::Done;
    let (mut done, open): (Vec<_>, Vec<_>) = sorted.into_iter().partition(is_done);
    done.extend(open);
    done
}

/// On the page of a goal: its tasks in order.
pub fn plan(app: &mut App, ui: &mut Ui, task: &TaskInfo) {
    app.read_flows();
    let Some(flows) = app.board.flows.known.clone() else {
        return;
    };
    let flow = flows
        .projects
        .iter()
        .find(|one| one.project == task.project);
    let goal = flow.and_then(|flow| flow.goals.iter().find(|one| one.info.key == task.key));
    let (Some(flow), Some(goal)) = (flow, goal) else {
        return;
    };
    let parts = in_order(
        goal.tasks
            .iter()
            .filter_map(|key| found(flow, key))
            .collect(),
    );
    kit::section_title(ui, "The plan", |_| {});
    let (share, said) = far(goal);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        kit::note(ui, said);
        bar(ui, share);
    });
    if goal.stage != Stage::Done {
        let words = "The work has begun by itself. You can change the plan or stop it at any time.";
        kit::note(ui, words);
    }
    let risky = parts
        .iter()
        .filter(|one| one.info.state != TaskState::Done && one.info.place.asks_first);
    let risky: Vec<_> = risky.map(|one| one.info.key.as_str()).collect();
    if !risky.is_empty() {
        let count = plural(risky.len() as u64, "risky task asks", "risky tasks ask");
        let words = format!("{count} you before the work: {}.", risky.join(", "));
        ui.horizontal_top(|ui| {
            kit::icon(ui, icons::WARNING, theme::ICON_LIST, Tone::Warn);
            kit::note(ui, words);
        });
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (index, one) in parts.iter().enumerate() {
            step(app, ui, flow, index + 1, one);
        }
    });
    ui.add_space(8.0);
}

fn step(app: &mut App, ui: &mut Ui, flow: &ProjectFlow, number: usize, task: &FlowTask) {
    let info = &task.info;
    let is_in =
        |one: &&murmur_proto::FlowStage| one.tasks.iter().any(|other| other.info.key == info.key);
    let stage = flow.stages.iter().find(is_in).map(|one| one.stage);
    let look = flow::look(stage.unwrap_or_else(|| flow::stage_of(info)));
    let title = format!("{number}. {}", text::plain_line(&info.title, 100));
    let row = Tall {
        id: Id::unique(("step of a plan", &info.key)),
        name: &format!("{title}, {}", look.word),
        glyph: Some((look.icon, look.tone)),
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        kit::two_lines(ui, &title);
        let after = match info.place.after.is_empty() {
            true => String::new(),
            false => format!(" · After {}", info.place.after.join(" and ")),
        };
        kit::small(ui, format!("{} · {}{after}", info.key, look.word));
        if let Some(risk) = info.place.careful.filter(|_| info.state != TaskState::Done) {
            let word = format!("Risky: {}", risk.words());
            kit::sign(ui, icons::WARNING, &word, Tone::Warn);
        }
        if !info.place.questions.is_empty() {
            kit::sign(ui, icons::HAND_PALM, "Waits for your answer", Tone::Warn);
        }
    });
    if response.clicked() {
        let room = app.here();
        app.open_task(ui.ctx(), &room, &info.key);
    }
}
