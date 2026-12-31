//! The tasks of one stage, and what each of them says.

use super::*;

const SHOWN: usize = 4;

pub fn show(app: &mut App, ui: &mut Ui, flows: &TaskFlows, flow: &ProjectFlow, one: &FlowStage) {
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
    let title = text::plain_line(&info.title, 100);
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
                Mark::Waits { what } => Some(text::plain_line(what, 60)),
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
