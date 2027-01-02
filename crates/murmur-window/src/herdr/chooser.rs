//! An empty pane asks which agent or view it shall show.

use eframe::egui::{Id, Rect, Ui, UiBuilder, vec2};

use super::{
    Where,
    actions::Act,
    look::{self, LINE, NARROW},
    parts::{arrows, bit, row, rows, say, write, write_named, write_right},
    tree::Id as PaneId,
    views, ways,
};
use crate::{
    app::App,
    navigation::Count,
    theme::{self, Palette},
    views::joining,
};

fn id(pane: PaneId, index: usize) -> Id {
    Id::unique(("herdr choice", pane, index))
}

pub fn show(app: &mut App, ui: &mut Ui, area: Rect, pane: PaneId) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let agents = app.herdr.agents.clone();
    let choices = app.choices();
    let all: Vec<_> = views::all().collect();
    let count = choices.len() + all.len();
    let wants = app.herdr.takes_keys(ui, pane);
    if let Some((_, Where::Best)) = wants {
        ui.memory_mut(|memory| memory.request_focus(id(pane, 0)));
        ui.ctx().request_repaint();
    }
    let place = area.shrink2(vec2(2.0, 0.0));
    // There the machine goes below the title, and the sign has to do as the state.
    let is_narrow = place.width() < NARROW;
    let height = theme::pressable(ui, if is_narrow { 2.0 * LINE + 2.0 } else { 26.0 });
    let head = 2.0 * LINE + 8.0;
    let mut chosen = None;
    let mut opened = None;
    let mut has_focus = false;
    rows(
        ui,
        place,
        "herdr choices",
        (head, height, count),
        |ui, index, area| {
            let line = area.shrink2(vec2(ch, 0.0));
            let Some(index) = index else {
                let line = line.with_max_y(line.top() + LINE);
                let ask = "What shall this pane show?";
                say(ui, line, &[bit(ask, p.warn).bold()]);
                let help = match choices.is_empty() {
                    true => "No agent is enabled in this workspace yet.",
                    false => "↑↓ move · enter show · esc back",
                };
                let below = line.translate(vec2(0.0, LINE + 2.0));
                say(ui, below, &[bit(help, p.faint)]);
                return;
            };
            let agent = choices.get(index).map(|at| &agents[*at]);
            let name = match agent {
                Some(agent) => format!("{}, {}, {}", agent.title, agent.who, agent.state.word()),
                None => {
                    let view = all[index - choices.len()];
                    Count::of(app, view).label(view)
                }
            };
            let response = row(ui, area, id(pane, index), false, &name);
            if response.has_focus() {
                has_focus = true;
                ui.painter().rect_filled(area, 0.0, p.selected);
                let stroke = eframe::egui::Stroke::new(1.0, p.accent);
                let kind = eframe::egui::StrokeKind::Inside;
                ui.painter().rect_stroke(area, 0.0, stroke, kind);
            }
            arrows(ui, &response, index, count, |index| id(pane, index));
            let Some(agent) = agent else {
                let view = all[index - choices.len()];
                ways::write_view(app, ui, line.with_max_y(line.top() + LINE), view, true);
                if response.clicked() {
                    opened = Some(view);
                }
                return;
            };
            let word = agent.state.word();
            let color = agent.state.color(ui);
            let sign = agent.state.sign(app.herdr.spaces.marks);
            write(ui, line, &[bit(sign, color)]);
            let wide = match is_narrow {
                true => 0.0,
                false => write_right(ui, line, &[bit(word, color)]),
            };
            let text = line.with_min_x(line.left() + 2.0 * ch);
            let text = text.with_max_x(text.right() - wide - ch);
            write_named(ui, text, &app.model.named_fully(&agent.who), p.text);
            if response.clicked() {
                chosen = Some(agent.shown.clone());
            }
        },
    );
    app.herdr.is_choosing |= has_focus;
    if let Some(chosen) = chosen {
        app.fill_pane(pane, chosen);
    }
    if let Some(view) = opened {
        app.focus_pane(pane, false);
        app.herdr_act(Act::View(view));
    }
    if choices.is_empty()
        && let Some(missing) = joining::missing(&app.model, "", &[])
    {
        let place = place
            .shrink2(vec2(ch, 0.0))
            .translate(vec2(0.0, head + height * count as f32));
        let place = place.with_max_y(area.bottom());
        let mut ui = ui.new_child(UiBuilder::new().id_salt("missing").max_rect(place));
        joining::explain(&mut ui, &missing, &joining::command(&app.model));
    }
}
