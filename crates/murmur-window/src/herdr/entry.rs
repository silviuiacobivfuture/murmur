//! The work of an agent as a terminal would show it. No text of an agent is ever
//! more than text.

use eframe::egui::{
    Color32, Frame, Label, Margin, Rect, Response, Role, Sense, TextFormat, Ui, WidgetInfo,
    text::LayoutJob, vec2,
};
use murmur_core::Address;

use super::{
    look::{self, LINE, NARROW},
    parts::{bit, word_width, write, write_right},
};
use crate::{
    app::App,
    icons, kit,
    text::{self, one_line},
    theme::{Actor, Palette, Tone},
    views::{
        work_entry::{Wish, piece},
        work_lines::{Fold, Line, Lines, What, stamp},
        work_text::entry,
        work_tree,
    },
    work::change,
};

/// The usual lines, and what the agent is doing now.
pub fn lines(app: &App, who: &Address) -> Lines {
    let mut lines = work_tree::work(app, who);
    if app.is_working(who)
        && let Some((_, agent)) = app.model.agent(who)
    {
        let what = match one_line(&agent.activity, 200) {
            text if text.is_empty() => "Working".to_owned(),
            text => text,
        };
        let stamp = stamp(&what);
        lines.push(
            "runs".into(),
            &[],
            stamp,
            What::Runs(format!("{} {what}…", icons::ASTERISK)),
        );
    }
    lines
}

/// Draws the lines that look different here. Returns whether this is one.
pub fn draw(app: &App, ui: &mut Ui, line: &Line, wish: &mut Option<Wish>) -> bool {
    let p = Palette::of(ui);
    match &line.what {
        What::Fold(look) => {
            if fold(ui, look).clicked() {
                *wish = Some(Wish::Toggle(line.key.clone()));
            }
        }
        What::Said {
            actor,
            name,
            about,
            at,
            ..
        } => {
            let Some(piece) = piece(app, at) else {
                return true;
            };
            let is_other = matches!(actor, Actor::Peer | Actor::Guest);
            let fill = match actor {
                Actor::Human => look::extra(ui).band,
                _ => Color32::TRANSPARENT,
            };
            let left = (2.0 * look::ch(ui)).round() as i8;
            let margin = Margin {
                left,
                ..Margin::ZERO
            };
            let frame = Frame::new().fill(fill).inner_margin(margin);
            let shown = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                if is_other {
                    let name = format!("From {name}");
                    title(ui, p.actor(*actor), &name, about, piece.entry.at);
                }
                entry(app, ui, at, piece, p.text, wish);
            });
            let all = shown.response.rect;
            // Screen readers hear who said it.
            shown
                .response
                .widget_info(|| WidgetInfo::labeled(Role::Article, true, name));
            if *actor == Actor::Human {
                let sign = Rect::from_min_size(all.min, vec2(2.0 * look::ch(ui), LINE));
                write(ui, sign, &[bit("❯", p.faint)]);
            } else if is_other {
                let bar = all.with_max_x(all.left() + 2.0);
                ui.painter().rect_filled(bar, 0.0, look::extra(ui).purple);
            }
        }
        What::Sent(at) => {
            let words = piece(app, at).and_then(|piece| change::sent(&piece.entry.text));
            let margin = Margin {
                left: (2.0 * look::ch(ui)).round() as i8,
                ..Margin::ZERO
            };
            let shown = Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let words = ink(ui, words.unwrap_or("It has no text."), p.text);
                ui.add(Label::new(words).wrap().selectable(true));
            });
            let all = shown.response.rect;
            let bar = all.with_max_x(all.left() + 2.0);
            ui.painter().rect_filled(bar, 0.0, look::extra(ui).purple);
        }
        What::Runs(what) => {
            let text = ink_plain(what, p.warn);
            ui.add(Label::new(text).wrap());
        }
        _ => return false,
    }
    true
}

fn title(ui: &mut Ui, color: Color32, name: &str, about: &str, at: Option<u64>) {
    let ch = look::ch(ui);
    let (_, place) = ui.allocate_space(vec2(ui.available_width(), LINE));
    let mut taken = 0.0;
    if let Some(at) = at {
        let when = text::when(at, text::now());
        taken = write_right(ui, place, &[bit(when, Palette::of(ui).faint).small()]) + ch;
    }
    let about = bit(format!(" {about}"), Palette::of(ui).faint).small();
    let name = bit(name, color).bold();
    write(ui, place.with_max_x(place.right() - taken), &[name, about]);
}

fn fold(ui: &mut Ui, fold: &Fold) -> Response {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let size = vec2(ui.available_width(), look::fold_height(ui));
    let (_, place) = ui.allocate_space(size);
    let response = ui.interact(place, ui.scope_id().with("fold"), Sense::click());
    let name = fold.words();
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, fold.is_open, &name));
    if response.hovered() {
        ui.painter().rect_filled(place, 0.0, p.raised);
    }
    let sign = if fold.is_open { "▾" } else { "▸" };
    write(ui, place, &[bit(sign, p.faint)]);
    let mut ends = Vec::new();
    if !fold.failed.is_empty() {
        ends.push(bit(&fold.failed, p.bad).bold().small());
    }
    if !fold.waits.is_empty() {
        ends.push(bit(fold.waits, p.warn).bold().small());
    } else if fold.is_running {
        ends.push(bit("Running", p.accent).bold().small());
    } else if fold.is_done {
        ends.push(bit("✓", p.faint).small());
    }
    // In a narrow pane what happened needs the room more than when.
    if let Some(at) = fold.at.filter(|_| ui.clip_rect().width() >= NARROW) {
        ends.push(bit(text::when(at, text::now()), p.faint).small());
    }
    let mut line = Vec::new();
    for end in ends {
        if !line.is_empty() {
            line.push(bit(" ", p.faint));
        }
        line.push(end);
    }
    let taken = write_right(ui, place, &line);
    let is_subagent = fold.actor == Some(Actor::Subagent);
    let title = match (is_subagent, fold.is_open) {
        (true, _) => bit(&fold.title, look::extra(ui).teal).bold(),
        (false, true) => bit(&fold.title, p.text),
        (false, false) => bit(&fold.title, p.soft),
    };
    let about = bit(format!(" {}", fold.about), p.faint).small();
    let place = Rect::from_min_max(
        place.min + vec2(2.0 * ch, 0.0),
        place.max - vec2(taken + ch, 0.0),
    );
    write(ui, place, &[title, about]);
    kit::focus_ring(ui, &response, 0);
    response
}

/// Goes to the end of the work. Returns whether it was pressed.
pub fn below(ui: &mut Ui, list: Rect, label: &str) -> bool {
    let p = Palette::of(ui);
    let size = vec2(word_width(ui, label), crate::theme::pressable(ui, 24.0));
    let corner = list.max - vec2(2.0 * look::ch(ui), 4.0) - size;
    let place = Rect::from_min_size(corner, size);
    let response = ui.interact(place, ui.scope_id().with("below"), Sense::click());
    let name = format!("{} below", label.trim_start_matches("↓ "));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    ui.painter().rect_filled(place, 0.0, p.accent);
    let text = place.shrink2(vec2(look::ch(ui), 0.0));
    write(ui, text.expand2(vec2(1.0, 0.0)), &[bit(label, p.on_accent)]);
    response.clicked()
}

fn format(color: Color32, is_bold: bool) -> TextFormat {
    let font = if is_bold {
        look::bold()
    } else {
        look::regular()
    };
    TextFormat {
        line_height: Some(LINE),
        ..TextFormat::simple(font, color)
    }
}

fn ink_plain(text: &str, color: Color32) -> LayoutJob {
    LayoutJob::single_section(text.to_owned(), format(color, false))
}

/// Headings, bold words and code get the colours that they have in a terminal.
pub fn ink(ui: &Ui, text: &str, color: Color32) -> LayoutJob {
    let (warn, teal) = (Palette::of(ui).tone(Tone::Warn), look::extra(ui).teal);
    let mut job = LayoutJob::default();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            job.append("\n", 0.0, format(color, false));
        }
        let signs = line.bytes().take_while(|byte| *byte == b'#').count();
        if (1..=6).contains(&signs) && line[signs..].starts_with(' ') {
            job.append(line, 0.0, format(warn, true));
            continue;
        }
        for (piece, ink) in pieces(line) {
            let format = match ink {
                Ink::Plain => format(color, false),
                Ink::Bold => format(color, true),
                Ink::Code => format(teal, false),
            };
            job.append(piece, 0.0, format);
        }
    }
    job
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Plain,
    Bold,
    Code,
}

/// The parts of a line, without the signs around bold words and code.
fn pieces(line: &str) -> Vec<(&str, Ink)> {
    let mut all = Vec::new();
    let mut rest = line;
    let mut from = 0;
    while let Some(at) = rest[from..].find(['*', '`']).map(|at| at + from) {
        let (sign, ink) = match rest[at..].starts_with("**") {
            true => ("**", Ink::Bold),
            false => ("`", Ink::Code),
        };
        let start = at + sign.len();
        let inner = rest.get(start..).filter(|_| rest[at..].starts_with(sign));
        let end = inner.and_then(|inner| inner.find(if ink == Ink::Bold { '*' } else { '`' }));
        let end = end.filter(|end| *end > 0 && rest[start + end..].starts_with(sign));
        let Some(end) = end else {
            // The sign means itself.
            from = at + if rest[at..].starts_with("**") { 2 } else { 1 };
            continue;
        };
        if at > 0 {
            all.push((&rest[..at], Ink::Plain));
        }
        all.push((&rest[start..start + end], ink));
        rest = &rest[start + end + sign.len()..];
        from = 0;
    }
    if !rest.is_empty() {
        all.push((rest, Ink::Plain));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_words_and_code_lose_their_signs() {
        use Ink::{Bold, Code, Plain};
        let cases: [(&str, &[(&str, Ink)]); 7] = [
            ("plain", &[("plain", Plain)]),
            ("a `b` c", &[("a ", Plain), ("b", Code), (" c", Plain)]),
            ("**é** `x`", &[("é", Bold), (" ", Plain), ("x", Code)]),
            ("2 * 3 ** 4 `", &[("2 * 3 ** 4 `", Plain)]),
            ("****", &[("****", Plain)]),
            ("``", &[("``", Plain)]),
            ("", &[]),
        ];
        for (line, expected) in cases {
            assert_eq!(pieces(line), expected, "{line}");
        }
    }
}
