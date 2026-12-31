//! The text itself: a field over the whole part, marks for formats, how long it is and
//! what that costs, when it counts, and what to do if somebody else changed it.

use eframe::egui::{
    Align, Frame, Id, Key, Layout, Margin, Modifiers, ScrollArea, TextBuffer, TextEdit, Ui,
    text::{CCursor, CCursorRange},
};
use murmur_proto::{Author, ContextOf};

use super::{doc, proposals::proposer, sign, writer};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    texts::Tab,
    theme::{self, Tone},
};

const FORMATS: [(&str, &str); 3] = [("Heading", "## "), ("List", "- "), ("Code", "`")];

pub fn show(app: &mut App, ui: &mut Ui) {
    let of = app.texts.of.clone();
    kit::foot(ui, "text save", |ui| save(app, ui, &of));
    let about = match &of {
        ContextOf::Global => "All of your agents read it, in all of your rooms.",
        ContextOf::Room => "All agents in this room read it, also those of other people.",
        ContextOf::Agent(_) => "Only this agent reads it. It comes before the other texts.",
    };
    kit::note(ui, about);
    let notes = doc(app).info.as_ref().map(|info| info.notes.clone());
    for note in notes.unwrap_or_default() {
        sign(
            ui,
            icons::WARNING,
            Tone::Warn,
            &crate::text::clean(&note),
            true,
        );
    }
    let asked = app.texts.to_decide(&of);
    if let Some(one) = asked.first().filter(|_| doc(app).tab != Tab::Proposals) {
        let words = format!("{} proposes a change", proposer(one));
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                if ui.add(Button::new("Look at it")).clicked() {
                    doc(app).tab = Tab::Proposals;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    sign(ui, icons::HAND_PALM, Tone::Warn, &words, false);
                });
            });
        });
    }
    if doc(app).is_behind() {
        behind(app, ui, &of);
    }
    field(app, ui);
}

fn field_id(app: &App) -> Id {
    let (room, name) = app.text_key();
    Id::unique(("text", room, name))
}

fn field(app: &mut App, ui: &mut Ui) {
    let id = field_id(app);
    let title = super::title(app, &app.texts.of);
    let doc = doc(app);
    let mut text = doc.shown().to_owned();
    let focused = ui.memory(|memory| memory.has_focus(id));
    let height = ui.available_height().max(140.0);
    let response = kit::entry(ui, focused)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_height(height - 20.0);
            ScrollArea::vertical()
                .id_salt("text field")
                .max_height(height - 20.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.add_sized(
                        ui.available_size(),
                        TextEdit::multiline(&mut text)
                            .id(id)
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .hint_text("What must these agents know? How must they work?")
                            .font(theme::regular(theme::written(ui)))
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner
        })
        .inner;
    response.widget_info(|| {
        eframe::egui::WidgetInfo::labeled(eframe::egui::Role::MultilineTextInput, true, &title)
    });
    if response.changed() {
        doc.edit(text);
    }
}

/// Puts a mark for a format where the Human writes, or takes it away.
fn format(app: &mut App, ui: &Ui, mark: &str) {
    let id = field_id(app);
    let doc = doc(app);
    let mut text = doc.shown().to_owned();
    let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let range = state.cursor.char_range();
    let end = text.chars().count();
    let (from, to) = range.map_or((end, end), |range| {
        let [from, to] = range.sorted_cursors();
        (from.index.0.min(end), to.index.0.min(end))
    });
    let place = marked(&mut text, mark, from, to);
    doc.edit(text);
    let at = CCursorRange::one(CCursor::new(place));
    state.cursor.set_char_range(Some(at));
    state.store(ui.ctx(), id);
    ui.memory_mut(|memory| memory.request_focus(id));
}

/// Returns where the cursor is then. All places are in characters.
fn marked(text: &mut String, mark: &str, from: usize, to: usize) -> usize {
    if mark == "`" {
        text.insert_text(mark, eframe::egui::text::CharIndex(to));
        text.insert_text(mark, eframe::egui::text::CharIndex(from));
        return if from == to { to + 1 } else { to + 2 };
    }
    let before: Vec<char> = text.chars().take(from).collect();
    let start = before
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |at| at + 1);
    let count = mark.chars().count();
    let line: String = text.chars().skip(start).take(count).collect();
    let bytes = text
        .char_indices()
        .nth(start)
        .map_or(text.len(), |(at, _)| at);
    match line == mark {
        true => {
            text.replace_range(bytes..bytes + mark.len(), "");
            to.saturating_sub(count).max(start)
        }
        false => {
            text.insert_str(bytes, mark);
            to + count
        }
    }
}

fn save(app: &mut App, ui: &mut Ui, of: &ContextOf) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let blocked = app.model.blocked();
    let when = app.when_text_counts(of);
    let doc = doc(app);
    let (text, most) = (doc.shown().to_owned(), doc.most());
    let count = text.chars().count();
    let is_unsaved = doc.is_unsaved();
    // The smallest phones have no room for the word.
    let unit = if ui.available_width() < 340.0 {
        ""
    } else {
        " characters"
    };
    let size = match count > most {
        true => format!("Too long: {count} of {most}{unit}"),
        false => format!("{count} of {most}{unit}"),
    };
    let tone = match count {
        _ if count > most => Tone::Bad,
        _ if count > most * 85 / 100 => Tone::Warn,
        _ => Tone::Plain,
    };
    kit::controls(ui, |ui| {
        for (name, mark) in FORMATS {
            if ui.add(Button::new(name)).clicked() {
                format(app, ui, mark);
            }
        }
        kit::right(ui, |ui| {
            kit::text(ui, size, theme::regular(theme::SMALL), Some(tone));
        });
    });
    let long = format!("At most {most} characters");
    let reason = blocked
        .or((count > most).then_some(long.as_str()))
        .or((!is_unsaved).then_some("Nothing changed"));
    // Four letters are about one token.
    let cost = match count {
        0 => "An empty text costs nothing.".into(),
        _ => format!("Each start costs about {} tokens more.", (count / 4).max(1)),
    };
    let about = format!("{when} {cost}");
    let button = Button::new("Save").primary().tip("Save (Ctrl+S)");
    let pressed = super::super::fields::setting(ui, "When it counts", &about, |ui| {
        ui.add(button.blocked(reason)).clicked()
    });
    let by_key = ui.input_mut(|input| {
        input.consume_key(Modifiers::COMMAND, Key::S)
            || input.consume_key(Modifiers::COMMAND, Key::Enter)
    });
    if (pressed || by_key) && reason.is_none() {
        app.save_text(text);
    }
}

/// Two wrote at the same time. Nothing is lost, and the Human chooses.
fn behind(app: &mut App, ui: &mut Ui, of: &ContextOf) {
    let blocked = app.model.blocked();
    let key = app.text_key();
    let doc = doc(app);
    let now = doc.info.as_ref().and_then(|info| info.versions.first());
    let who = now.map_or("Somebody".into(), |now| {
        writer(&now.by, now.machine.as_ref())
    });
    let place = now.filter(|now| now.by == Author::Human);
    let place = place.and_then(|now| now.machine.as_ref());
    let place = place.map_or(String::new(), |machine| format!(" on {machine}"));
    let words = format!("{who} saved another text{place} meanwhile");
    sign(ui, icons::WARNING, Tone::Warn, &words, false);
    let mine = doc.shown().to_owned();
    ScrollArea::vertical()
        .id_salt("behind")
        .max_height(ui.available_height() * 0.4)
        .auto_shrink([false, true])
        .show(ui, |ui| kit::diff(ui, doc.now(), &mine));
    let over = doc.now_id().to_owned();
    let (mut is_mine, mut is_theirs) = (false, false);
    kit::controls(ui, |ui| {
        is_mine = ui.add(Button::new("Keep mine").blocked(blocked)).clicked();
        is_theirs = ui.add(Button::new("Take the saved one")).clicked();
    });
    if is_mine {
        doc.over = over.clone();
        app.write_text(key, of.clone(), mine, over);
    } else if is_theirs {
        app.replace_draft("Your text is gone", |doc| doc.draft = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_goes_to_the_start_of_the_line_and_away_again() {
        let mut text = "one\ntwö".to_owned();
        assert_eq!(marked(&mut text, "- ", 6, 6), 8);
        assert_eq!(text, "one\n- twö");
        assert_eq!(marked(&mut text, "- ", 8, 8), 6);
        assert_eq!(text, "one\ntwö");
        assert_eq!(marked(&mut text, "`", 4, 7), 9);
        assert_eq!(text, "one\n`twö`");
    }
}
