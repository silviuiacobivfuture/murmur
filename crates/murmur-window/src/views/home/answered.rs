//! What was answered in the last minutes, and the answers that are new.

use eframe::egui::{Align, Id, Label, Layout, Ui};
use murmur_core::{Address, Recipient};
use murmur_proto::InboxItem;

use super::{AFTER, FIRST_ANSWERS, MORE, more, who_waits, whose};
use crate::{
    app::{App, View},
    icons,
    inbox::{Done, answerer, key_of},
    kit::{self, Button, Row},
    place::Spot,
    text,
    theme::{self, Palette, Tone},
    top,
    views::home_rows::{self, LINE, PADDING, SMALL_LINE, few_lines},
};

/// What agents answered that the Human has not read.
pub fn new(app: &mut App, ui: &mut Ui, all: &[InboxItem]) {
    if all.is_empty() {
        return;
    }
    kit::section_title(ui, "New answers", |ui| {
        let read = Button::new("Mark all as read").icon(icons::CHECKS);
        if ui.add(read.blocked(app.model.blocked())).clicked() {
            app.mark_read(ui.ctx(), all, true);
        }
    });
    let shown = all.len().min(FIRST_ANSWERS + app.home.answers);
    home_rows::list(ui, |ui| {
        for entry in &all[..shown] {
            if !home_rows::answer(app, ui, entry) {
                continue;
            }
            app.mark_read(ui.ctx(), std::slice::from_ref(entry), true);
            if entry.is_of_router() {
                app.go(View::Router);
                continue;
            }
            if let Some((agent, group)) = answerer(app, entry) {
                let view = match group {
                    Some(_) => View::Messages,
                    None => View::Work,
                };
                let spot = Spot {
                    room: entry.room.clone(),
                    view,
                    who: Some(group.unwrap_or(agent)),
                };
                app.go_to(ui.ctx(), spot);
            }
        }
    });
    if more(ui, all.len() - shown) {
        app.home.answers += MORE;
    }
    ui.add_space(AFTER);
}

/// What does not wait any more, with who answered it.
pub fn show(app: &mut App, ui: &mut Ui, all: &[Done]) {
    if all.is_empty() {
        return;
    }
    kit::section_title(ui, "Answered", |_| {});
    kit::note(ui, "They stay here for 10 minutes.");
    let mut chosen = None;
    home_rows::list(ui, |ui| {
        for done in all {
            let who = who_waits(app, &done.entry);
            if row(app, ui, done, who.as_ref()) {
                chosen = who.map(|who| (done.entry.room.clone(), who));
            }
        }
    });
    ui.add_space(AFTER);
    if let Some((room, who)) = chosen {
        let spot = Spot {
            room,
            view: View::Work,
            who: Some(Recipient::Agent(who)),
        };
        app.go_to(ui.ctx(), spot);
    }
}

/// Returns whether it was pressed. It leads to the agent, if there is one.
fn row(app: &App, ui: &mut Ui, done: &Done, who: Option<&Address>) -> bool {
    /// The time at the right.
    const TIME: f32 = 74.0;
    let p = Palette::of(ui);
    let title = top::title(app, &done.entry);
    let how = app.how_ended(done);
    let is_no = ["Denied", "Refused", "You said no"];
    let glyph = match is_no.iter().any(|word| how.starts_with(word)) {
        true => icons::X_CIRCLE,
        false => icons::CHECK_CIRCLE,
    };
    let name = format!("{title}: {how}");
    let width = ui.available_width() - theme::ICON_LIST - 10.0;
    let medium = theme::medium(theme::BODY);
    let (title, high) = few_lines(ui, title, medium, p.text, width - TIME);
    let small = theme::regular(theme::SMALL);
    let (how, tall) = few_lines(ui, how, small, p.soft, width);
    let several = app.rooms().len() > 1;
    let below = if several { SMALL_LINE + 2.0 } else { 0.0 };
    let high = high.max(LINE);
    let height = high + 2.0 + tall + below + 2.0 * PADDING;
    let contents = |ui: &mut Ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(PADDING);
            kit::line(ui, high, |ui| {
                kit::right(ui, |ui| {
                    kit::faint(ui, text::when(done.at, text::now()));
                    let down = Layout::top_down(Align::Min);
                    ui.with_layout(down, |ui| ui.add(Label::new(title).wrap()));
                });
            });
            ui.add(Label::new(how).wrap());
            if several {
                kit::line(ui, SMALL_LINE, |ui| whose(app, ui, &done.entry));
            }
        });
    };
    let line = Row {
        id: Id::unique(("answered", key_of(&done.entry))),
        height,
        selected: false,
        bleed: kit::PADDING,
        name: &name,
    };
    match who {
        Some(_) => home_rows::row(app, ui, &done.entry.room, &line, contents),
        None => {
            let across = Layout::left_to_right(Align::Center);
            let size = eframe::egui::vec2(ui.available_width(), height);
            ui.allocate_ui_with_layout(size, across, |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                contents(ui);
            });
            false
        }
    }
}
