//! The way from one question of a dialog to the next: all of them in a line, each with its
//! number, or with a check once it has an answer.

use eframe::egui::{CornerRadius, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use murmur_proto::Choice;

use super::draft::Draft;
use crate::{
    icons, kit, text,
    theme::{self, Palette, RADIUS},
};

/// Between two of them.
const BETWEEN: f32 = 16.0;
const GAP: f32 = 6.0;

/// Returns the one that was pressed.
pub fn steps(ui: &mut Ui, questions: &[Choice], drafts: &[Draft], current: usize) -> Option<usize> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(BETWEEN, 0.0);
        for (index, (question, draft)) in questions.iter().zip(drafts).enumerate() {
            if step(ui, index, question, draft.is_answer(), index == current) {
                chosen = Some(index);
            }
        }
    });
    chosen.filter(|chosen| *chosen != current)
}

fn step(ui: &mut Ui, index: usize, question: &Choice, has_answer: bool, is_shown: bool) -> bool {
    let p = Palette::of(ui);
    let topic = text::one_line(&question.header, 40);
    let word = match topic.is_empty() {
        true => format!("Question {}", index + 1),
        false => topic,
    };
    let (sign, font, tone) = match has_answer {
        true => (icons::CHECK.to_owned(), theme::icon(theme::ICON), p.good),
        false => ((index + 1).to_string(), theme::medium(theme::BODY), p.faint),
    };
    let color = if is_shown { p.text } else { p.soft };
    let painter = ui.painter();
    let sign = painter.layout_no_wrap(sign, font, tone);
    let name = painter.layout_no_wrap(word.clone(), theme::medium(theme::BODY), color);
    let width = sign.size().x + GAP + name.size().x;
    let height = theme::pressable(ui, theme::CONTROL);
    let least = if theme::is_small(ui) { height } else { 0.0 };
    let size = vec2(width.max(least), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let said = match has_answer {
        true => format!("Question {}: {word}, has an answer", index + 1),
        false => format!("Question {}: {word}", index + 1),
    };
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_shown, &said));
    let painter = ui.painter();
    let middle = rect.center().y;
    let at = pos2(rect.left(), middle - sign.size().y / 2.0);
    let left = rect.left() + sign.size().x + GAP;
    painter.galley(at, sign, tone);
    let end = left + name.size().x;
    painter.galley(pos2(left, middle - name.size().y / 2.0), name, color);
    if is_shown {
        let line = Rect::from_min_max(
            pos2(rect.left(), rect.bottom() - 5.5),
            pos2(end, rect.bottom() - 3.0),
        );
        painter.rect_filled(line, CornerRadius::same(2), p.agent);
    }
    kit::focus_ring(
        ui,
        &response.clone().with_new_rect(rect.expand2(vec2(6.0, 0.0))),
        RADIUS,
    );
    response.clicked()
}
