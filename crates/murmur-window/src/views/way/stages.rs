//! The stages of a project in order: across where there is room, and else one below the
//! other. A task can be dragged to another stage, or moved with its menu.

use eframe::egui::{
    Align2, CornerRadius, CursorIcon, Label, Pos2, Rect, Role, Sense, Shape, Stroke, TextFormat,
    Ui, UiBuilder, WidgetInfo, pos2, text::LayoutJob, vec2,
};
use murmur_proto::{
    Check, FlowStage, FlowTask, Mark, Preset, ProjectFlow, Stage, StuckWhy, TaskFlows, Turn,
    WorkRole,
};

use super::{APART, is_whole, moves, trend::lasts, turn_whole};
use crate::{
    app::App,
    board::Part,
    flow, icons,
    kit::{self, Button, Tall},
    text::{self, one_line, plural},
    theme::{self, Palette, Tone},
};

const SHOWN: usize = 4;
/// Between two stages.
const GAP: f32 = 24.0;
/// From here on they are beside each other.
const ACROSS: f32 = 760.0;
/// Before a stage that is below another.
const INDENT: f32 = 34.0;
const ARC: f32 = 34.0;

pub fn show(app: &mut App, ui: &mut Ui, flows: &TaskFlows, flow: &ProjectFlow) {
    let is_free = flow.rules.preset == Preset::Off;
    let mut is_list = false;
    let title = if is_free {
        "Tasks"
    } else {
        "The way of a task"
    };
    kit::section_title(ui, title, |ui| {
        is_list = ui.add(Button::new("As a list")).clicked();
    });
    if is_list {
        app.show_project(&flow.project, Part::List);
    }
    // What waits for later is no step on the way.
    let shown = flow
        .stages
        .iter()
        .filter(|one| one.stage != Stage::Later && !(is_free && one.stage == Stage::Review));
    let shown: Vec<_> = shown.collect();
    let back = flow
        .stages
        .iter()
        .filter(|one| matches!(one.stage, Stage::InWork | Stage::Review))
        .flat_map(|one| &one.tasks)
        .filter(|task| task.rounds > 0)
        .count();
    let has_review = shown.iter().any(|one| one.stage == Stage::Review);
    let back = (back > 0 && has_review)
        .then(|| format!("{} came back", plural(back as u64, "task", "tasks")));
    match ui.available_width() >= ACROSS {
        true => across(app, ui, flows, flow, &shown, back.as_deref()),
        false => down(app, ui, flows, flow, &shown, back.as_deref()),
    }
    ui.add_space(APART);
    let later = flow.stages.iter().find(|one| one.stage == Stage::Later);
    if let Some(later) = later.filter(|later| later.count > 0) {
        kit::section_title(ui, &format!("Later ({})", later.count), |_| {});
        let place = ui.vertical(|ui| tasks(app, ui, flows, flow, later));
        moves::stage_shown(ui, place.response.rect, Stage::Later);
        ui.add_space(APART);
    }
}

fn across(
    app: &mut App,
    ui: &mut Ui,
    flows: &TaskFlows,
    flow: &ProjectFlow,
    shown: &[&FlowStage],
    back: Option<&str>,
) {
    let count = shown.len().max(1) as f32;
    let width = (ui.available_width() - GAP * (count - 1.0)) / count;
    if let Some(back) = back {
        let (above, _) = ui.allocate_exact_size(vec2(ui.available_width(), ARC), Sense::hover());
        let at = |stage| {
            let place = shown.iter().position(|one| one.stage == stage);
            place.map(|place| above.left() + (width + GAP) * place as f32 + theme::ICON_LIST / 2.0)
        };
        if let (Some(work), Some(review)) = (at(Stage::InWork), at(Stage::Review)) {
            arc(ui, above, work, review, back);
        }
    }
    let row = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let mut places = Vec::new();
        for (index, one) in shown.iter().enumerate() {
            let place = ui.allocate_ui(vec2(width, 0.0), |ui| {
                ui.set_width(width);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let look = flow::look(one.stage);
                    let dot = kit::icon(ui, look.icon, theme::ICON_LIST, look.tone).rect;
                    if index + 1 < shown.len() {
                        let to = ui.max_rect().left() + width + GAP - 6.0;
                        let line = Stroke::new(2.0, Palette::of(ui).selected);
                        let across = dot.right() + 10.0..=to;
                        let painter = ui.painter().with_clip_rect(ui.clip_rect());
                        painter.hline(across, dot.center().y, line);
                    }
                    stage(app, ui, flows, flow, one, None);
                });
            });
            places.push((place.response.rect, one.stage));
        }
        places
    });
    // A place to drop is as high as the highest.
    let bottom = row.response.rect.bottom();
    for (mut place, stage) in row.inner {
        place.max.y = bottom;
        moves::stage_shown(ui, place, stage);
    }
}

/// From review back into the work.
fn arc(ui: &Ui, above: Rect, work: f32, review: f32, word: &str) {
    const ROUND: f32 = 14.0;
    let p = Palette::of(ui);
    let (top, bottom) = (above.top() + 10.0, above.bottom() - 2.0);
    let corner = |center: Pos2, from: f32| {
        (0..=8).map(move |step| {
            let turn = from + std::f32::consts::FRAC_PI_2 * step as f32 / 8.0;
            center + ROUND * eframe::egui::Vec2::angled(turn)
        })
    };
    let half = std::f32::consts::PI;
    let mut points = vec![pos2(work, bottom - 5.0)];
    points.extend(corner(pos2(work + ROUND, top + ROUND), half));
    points.extend(corner(pos2(review - ROUND, top + ROUND), 1.5 * half));
    points.push(pos2(review, bottom));
    let painter = ui.painter();
    painter.add(Shape::line(points, Stroke::new(2.0, p.bad)));
    let head = vec![
        pos2(work - 5.0, bottom - 6.0),
        pos2(work + 5.0, bottom - 6.0),
        pos2(work, bottom + 1.0),
    ];
    painter.add(Shape::convex_polygon(head, p.bad, Stroke::NONE));
    let word = painter.layout_no_wrap(word.into(), theme::medium(theme::SMALL), p.bad);
    let size = vec2(word.size().x + 34.0, 20.0);
    let place = Rect::from_center_size(pos2((work + review) / 2.0, top), size);
    painter.rect_filled(place, CornerRadius::ZERO, p.page);
    let glyph = theme::icon(theme::ICON_SMALL);
    let at = place.left_center() + vec2(8.0, 0.0);
    painter.text(
        at,
        Align2::LEFT_CENTER,
        icons::ARROW_BEND_UP_LEFT,
        glyph,
        p.bad,
    );
    let at = pos2(place.left() + 26.0, place.center().y - word.size().y / 2.0);
    painter.galley(at, word, p.bad);
}

fn down(
    app: &mut App,
    ui: &mut Ui,
    flows: &TaskFlows,
    flow: &ProjectFlow,
    shown: &[&FlowStage],
    back: Option<&str>,
) {
    for (index, one) in shown.iter().enumerate() {
        let back = back.filter(|_| one.stage == Stage::Review);
        let all = ui.available_rect_before_wrap();
        let look = flow::look(one.stage);
        let mut inside = all;
        inside.min.x += INDENT;
        let inside = UiBuilder::new().max_rect(inside);
        let place = ui.scope_builder(inside, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            stage(app, ui, flows, flow, one, back);
        });
        let place = place.response.rect;
        let size = eframe::egui::Vec2::splat(theme::ICON_LIST);
        let dot = Rect::from_min_size(place.min - vec2(INDENT, -6.0), size);
        let color = Palette::of(ui).tone(look.tone);
        let glyph = theme::icon(theme::ICON_LIST);
        let painter = ui.painter();
        painter.text(dot.center(), Align2::CENTER_CENTER, look.icon, glyph, color);
        if index + 1 < shown.len() {
            let line = Stroke::new(2.0, Palette::of(ui).selected);
            let below = dot.bottom() + 8.0..=place.bottom() + GAP - 2.0;
            ui.painter().vline(dot.center().x, below, line);
        }
        let place = Rect::from_min_max(pos2(all.left(), place.top()), place.max);
        moves::stage_shown(ui, place, one.stage);
        ui.add_space(GAP - 8.0);
    }
}

fn stage(
    app: &mut App,
    ui: &mut Ui,
    flows: &TaskFlows,
    flow: &ProjectFlow,
    one: &FlowStage,
    back: Option<&str>,
) {
    let p = Palette::of(ui);
    let look = flow::look(one.stage);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let mut job = LayoutJob::default();
        job.wrap.max_width = ui.available_width();
        let count = match one.count {
            0 => p.faint,
            _ => p.text,
        };
        let format = |font, color| TextFormat {
            valign: eframe::egui::Align::BOTTOM,
            ..TextFormat::simple(font, color)
        };
        job.append(
            &one.count.to_string(),
            0.0,
            format(theme::bold(26.0), count),
        );
        let mut name = format(theme::medium(theme::BODY), p.text);
        // Both stand on the same line.
        name.line_height = Some(28.0);
        job.append(&look.word, 8.0, name);
        ui.add(Label::new(job).selectable(false));
        kit::small(ui, who_does(app, one.stage, flows, flow));
        if let Some(usual) = one.usual_ms {
            kit::small(ui, format!("Usually {}", lasts(usual)));
        }
        if flow.rules.preset != Preset::Off {
            let (asks, held) = gate(app, one.stage, flow);
            if !asks.is_empty() && checked_before(ui, one.stage, &asks.join(", ")) {
                app.show_project(&flow.project, Part::Checks);
            }
            if let Some(held) = held {
                kit::sign(ui, icons::LOCK, &held, Tone::Warn);
            }
        }
        if let Some(back) = back {
            kit::sign(ui, icons::ARROW_BEND_UP_LEFT, back, Tone::Bad);
        }
    });
    tasks(app, ui, flows, flow, one);
}

/// What a task has to pass before it comes in here. It leads to the checks.
fn checked_before(ui: &mut Ui, stage: Stage, asks: &str) -> bool {
    let words = format!("Checked before: {asks}");
    let place = ui.scope(|ui| {
        kit::sign(ui, icons::SHIELD_CHECK, &words, Tone::Plain);
        if theme::is_small(ui) {
            ui.set_min_height(theme::control(ui));
        }
    });
    let id = ui.scope_id().with(("gate", stage.word()));
    let response = ui.interact(place.response.rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
    kit::focus_ring(ui, &response, theme::RADIUS);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response
        .on_hover_text("Change what murmur checks")
        .clicked()
}

fn who_does(app: &App, stage: Stage, flows: &TaskFlows, flow: &ProjectFlow) -> String {
    let lead = flows.lead.as_ref().map(|lead| app.model.title(lead));
    let few = |role: WorkRole| {
        let of = flow.people.iter().filter(|one| one.roles.contains(&role));
        let names: Vec<_> = of.map(|one| app.model.title(&one.agent)).collect();
        match names.len() {
            0 => None,
            1 | 2 => Some(names.join(", ")),
            more => Some(plural(more as u64, "agent", "agents")),
        }
    };
    match stage {
        Stage::Later => "Nobody yet".into(),
        Stage::ToDo => match lead {
            Some(lead) => format!("{lead} gives it out"),
            None => "There is no lead".into(),
        },
        Stage::InWork => few(WorkRole::Worker).unwrap_or_else(|| "There is no worker".into()),
        Stage::Review => few(WorkRole::Reviewer)
            .or(lead)
            .unwrap_or_else(|| "There is no reviewer".into()),
        Stage::You => "You".into(),
        Stage::Done => "The last 14 days".into(),
    }
}

/// What a task has to pass before it comes into a stage, and how many do not now.
fn gate(app: &App, stage: Stage, flow: &ProjectFlow) -> (Vec<String>, Option<String>) {
    let has = |check| flow.rules.has(check);
    let said = |all: &[(bool, &str)]| -> Vec<String> {
        let on = all.iter().filter(|(is_on, _)| *is_on);
        on.map(|(_, word)| (*word).to_owned()).collect()
    };
    match stage {
        Stage::InWork => {
            let waiting = flow.stages.iter().filter(|one| one.stage == Stage::ToDo);
            let is_held = |task: &&FlowTask| {
                let place = &task.info.place;
                place.not_ready.is_some() || place.asks_first || !place.questions.is_empty()
            };
            let held = waiting.flat_map(|one| &one.tasks).filter(is_held).count();
            let word = match held {
                1 => "does not pass yet",
                _ => "do not pass yet",
            };
            let tasks = plural(held as u64, "task", "tasks");
            let asks = [
                (has(Check::Ready), "ready"),
                (has(Check::Order), "in order"),
                (has(Check::Careful), "allowed if risky"),
            ];
            (said(&asks), (held > 0).then(|| format!("{tasks} {word}")))
        }
        Stage::Review => (program(app, flow), None),
        Stage::You if !has(Check::Review) => (program(app, flow), None),
        Stage::You | Stage::Done => {
            let is_yours = stage == Stage::Done && has(Check::YouFinish);
            let asks = [
                (has(Check::Review), "reviewed"),
                (has(Check::Proof), "each point tried"),
                (is_yours, "finished by you"),
            ];
            (said(&asks), None)
        }
        Stage::Later | Stage::ToDo => (Vec::new(), None),
    }
}

fn program(app: &App, flow: &ProjectFlow) -> Vec<String> {
    let command = app
        .project(&flow.project)
        .and_then(|one| one.program.as_deref());
    let command = command.filter(|_| flow.rules.has(Check::Program));
    command
        .map(|command| one_line(command, 40))
        .into_iter()
        .collect()
}

fn tasks(app: &mut App, ui: &mut Ui, flows: &TaskFlows, flow: &ProjectFlow, one: &FlowStage) {
    let word = one.stage.word();
    let is_open = is_whole(app, &flow.project, word);
    let most = if is_open { one.tasks.len() } else { SHOWN };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for task in one.tasks.iter().take(most) {
            line(app, ui, flows, flow, one.stage, task);
        }
        if one.tasks.is_empty() {
            kit::small(ui, "No task here");
        }
        let more = one.count.saturating_sub(most.min(one.tasks.len()));
        if more == 0 && !is_open {
            return;
        }
        let label = match is_open {
            true => "Show fewer".to_owned(),
            false => format!("Show {more} more"),
        };
        let name = format!("{label} in {word}");
        if ui.add(Button::new(&label).named(&name).small()).clicked() {
            turn_whole(app, &flow.project, word);
        }
    });
}

fn line(
    app: &mut App,
    ui: &mut Ui,
    flows: &TaskFlows,
    flow: &ProjectFlow,
    stage: Stage,
    task: &FlowTask,
) {
    let info = &task.info;
    let slow = flow.stuck.iter().filter(|one| one.key == info.key);
    let slow: Vec<_> = slow.map(|one| &one.why).collect();
    let is_done = stage == Stage::Done;
    let title = one_line(&info.title, 100);
    let since = text::span(task.entered, text::now());
    let mut said = vec![title.clone(), info.key.clone(), stage.word().to_owned()];
    said.extend(slow.iter().map(|why| flow::stuck(why).0));
    said.push(format!("since {since}"));
    let moves = moves::of(info);
    let row = Tall {
        id: moves::id(&info.key),
        name: &said.join(", "),
        glyph: None,
        leads: false,
    };
    let mut chosen = None;
    let response = kit::tall_row(ui, &row, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let side = match moves.is_empty() {
            true => 0.0,
            false => theme::pressable(ui, 32.0),
        };
        let all = ui.available_rect_before_wrap();
        let (words, beside) = all.split_left_right_at_x(all.right() - side);
        ui.scope_builder(UiBuilder::new().max_rect(words), |ui| {
            kit::two_lines(ui, &title);
            let time = match is_done {
                true => text::when(task.entered, text::now()),
                false => since.clone(),
            };
            kit::small(ui, format!("{} · {time}", info.key));
            if !is_done {
                signs(app, ui, flows, task, &slow);
            }
        });
        if side > 0.0 {
            let place = Rect::from_min_size(beside.min - vec2(0.0, 4.0), vec2(side, side));
            ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                chosen = moves::menu(app, ui, info, &moves);
            });
        }
    });
    moves::task_shown(ui, response.rect, &info.key);
    if response.has_focus() {
        app.board.marked = Some(info.key.clone());
    }
    if response.clicked() {
        chosen = Some(moves::Chosen::Open);
    }
    if let Some(chosen) = chosen {
        moves::run(app, ui.ctx(), info, chosen);
    }
}

/// Whose turn it is, and what is in the way.
fn signs(app: &App, ui: &mut Ui, flows: &TaskFlows, task: &FlowTask, slow: &[&StuckWhy]) {
    let has = |fits: fn(&StuckWhy) -> bool| slow.iter().any(|why| fits(why));
    if task.rounds > 0 && !has(|why| matches!(why, StuckWhy::Rounds { .. })) {
        let word = format!("Round {}", task.rounds.saturating_add(1));
        let times = plural(task.rounds.into(), "time", "times");
        kit::sign(ui, icons::ARROW_BEND_UP_LEFT, &word, Tone::Plain)
            .on_hover_text(format!("Given back {times}"));
    }
    if !has(|why| matches!(why, StuckWhy::Outside { .. })) {
        turn(app, ui, flows, task);
    }
    let place = &task.info.place;
    if let Some(risk) = place.careful {
        let tip = format!("Risky: {}", risk.words());
        kit::sign(ui, icons::WARNING, "Risky", Tone::Warn).on_hover_text(tip);
    }
    for why in slow {
        kit::sign(ui, icons::WARNING, &flow::stuck(why).0, Tone::Bad);
    }
    if let Some(why) = &place.not_ready
        && task.turn != Some(Turn::You)
    {
        let word = format!("Not yet: {}", one_line(why, 80));
        kit::sign(ui, icons::LOCK, &word, Tone::Plain);
    }
}

fn turn(app: &App, ui: &mut Ui, flows: &TaskFlows, task: &FlowTask) {
    let name = |ui: &mut Ui, who| {
        let named = app.model.named(who);
        kit::line(ui, 18.0, |ui| {
            kit::agent_name(ui, &named, theme::regular(theme::SMALL), "");
        });
    };
    match &task.turn {
        None => {}
        Some(Turn::You) => {
            kit::sign(ui, icons::HAND_PALM, "Your turn", Tone::Warn);
        }
        Some(Turn::Agent { agent }) => name(ui, agent),
        Some(Turn::Lead) => match &flows.lead {
            Some(lead) => name(ui, lead),
            None => {
                kit::sign(ui, icons::CROWN, "Needs a lead", Tone::Plain);
            }
        },
        Some(Turn::Plane) => {
            let word = "On its way to Plane";
            kit::sign(ui, icons::ARROWS_CLOCKWISE, word, Tone::Plain);
        }
        Some(Turn::Outside) => {
            let what = task.info.marks.iter().find_map(|mark| match mark {
                Mark::Waits { what } => Some(one_line(what, 60)),
                _ => None,
            });
            let word = match what {
                Some(what) => format!("Waits for {what}"),
                None => "Waits for something else".into(),
            };
            kit::sign(ui, icons::CLOCK, &word, Tone::Plain);
        }
    }
}
