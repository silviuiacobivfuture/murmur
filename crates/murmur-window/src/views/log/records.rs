//! The records themselves. One opens in place, with why and what to do.

use eframe::egui::{Align, Id, Label, Layout, RichText, Ui, vec2};

use super::events;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Tall},
    logs::{
        list::{Entry, Kind},
        words,
    },
    overlays::failure_lines,
    text,
    theme::{self, Palette, Tone},
};

/// Older ones are read when the end is so near.
const NEAR: f32 = 600.0;

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    let top = ui.cursor().top();
    if std::mem::take(&mut app.logs.to_top) {
        ui.scroll_to_cursor(Some(Align::TOP));
    }
    let seen = ui.clip_rect();
    app.logs.is_scrolled = seen.top() - top > 8.0;
    let list = app.logs.list();
    if !list.is_loaded {
        match list.failure.clone() {
            Some(failure) => {
                failure_lines(ui, &failure);
                if ui.add(Button::new("Try again").primary()).clicked() {
                    app.read_log();
                }
            }
            None => kit::loading(ui, "Reading the log of each machine"),
        }
        return;
    }
    events::away(app, ui);
    fresh(app, ui);
    let entries = app.logs.list().shown().to_vec();
    let now = text::now();
    let mut day = text::day(now);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for entry in &entries {
            let is_of = text::day(entry.at);
            if is_of != day {
                ui.add_space(8.0);
                kit::small(ui, text::day_name(entry.at, now));
                ui.add_space(4.0);
                day = is_of;
            }
            record(app, ui, entry);
        }
    });
    let list = app.logs.list();
    if entries.is_empty() && list.is_end {
        return match app.logs.around.is_some() {
            true => kit::empty(
                ui,
                icons::CLOCK,
                "No record fits",
                "Nothing is known of this time.",
            ),
            false => events::nothing(app, ui),
        };
    }
    if let Some(failure) = list.failure.clone() {
        failure_lines(ui, &failure);
        if ui.add(Button::new("Try again")).clicked() {
            app.read_older();
        }
        return;
    }
    if list.is_end {
        kit::small(ui, "There is nothing older with these filters.");
        return;
    }
    let is_busy = list.busy == Some(Kind::Older);
    let is_near = ui.cursor().top() - seen.bottom() < NEAR;
    let word = match is_busy {
        true => "Reading older events",
        false => "Show older events",
    };
    let blocked = is_busy.then_some("This usually takes a moment");
    if ui.add(Button::new(word).blocked(blocked)).clicked() || (is_near && !is_busy) {
        app.read_older();
    }
}

/// New ones wait while somebody reads, so that nothing moves.
fn fresh(app: &mut App, ui: &mut Ui) {
    if app.logs.around.is_some() {
        return;
    }
    let list = app.logs.list();
    let (held, is_behind) = (list.held(), list.is_behind);
    if held == 0 && !is_behind {
        return;
    }
    if !app.logs.is_scrolled && list.chosen.is_none() {
        // Nobody reads any more.
        match is_behind {
            true => app.read_log(),
            false => app.logs.show_held(),
        }
        return;
    }
    let word = match is_behind {
        true => "Show the new events".to_owned(),
        false => format!(
            "Show {}",
            text::plural(held as u64, "new event", "new events")
        ),
    };
    // It stays at the top of what is seen.
    let corner = vec2(
        0.0,
        (ui.clip_rect().top() - ui.cursor().top()).max(0.0) + 4.0,
    );
    let place = eframe::egui::Rect::from_min_size(
        ui.cursor().min + corner,
        vec2(ui.available_width(), theme::CONTROL),
    );
    let layer = ui.layer_id();
    let above =
        eframe::egui::LayerId::new(eframe::egui::Order::Middle, layer.id.with("new events"));
    let builder = eframe::egui::UiBuilder::new()
        .max_rect(place)
        .layer_id(above)
        .layout(Layout::top_down(Align::Center));
    let button = Button::new(&word).icon(icons::ARROW_UP).primary();
    let clicked = ui
        .scope_builder(builder, |ui| ui.add(button).clicked())
        .inner;
    if clicked {
        match is_behind {
            true => app.read_log(),
            false => app.logs.show_held(),
        }
    }
}

fn record(app: &mut App, ui: &mut Ui, entry: &Entry) {
    let (glyph, tone, severity) = words::level(entry.record.level);
    let is_open = app.logs.list().chosen.as_ref() == Some(&entry.key);
    let is_small = theme::is_small(ui);
    let mut said = text::clean(&entry.record.text);
    if entry.record.times > 1 {
        said += &format!(" ({} times)", entry.record.times);
    }
    let (time, part) = (words::second(entry.at), words::part(entry.record.part));
    let machine = entry.machine.as_str();
    let about = format!("{machine} · {part} · {time}");
    let name = format!("{severity}, {time}, {machine}, {part}: {said}");
    let tall = Tall {
        id: Id::unique(("log record", &entry.key)),
        name: &name,
        glyph: Some((glyph, tone)),
        leads: false,
    };
    let response = kit::tall_row(ui, &tall, |ui| {
        let p = Palette::of(ui);
        let words = RichText::new(&said)
            .font(theme::regular(theme::BODY))
            .color(p.text);
        let words = Label::new(words).wrap().selectable(false);
        if is_small {
            ui.add(words);
            kit::small(ui, &about);
            return;
        }
        ui.horizontal_top(|ui| {
            for (width, word) in [(66.0, time.as_str()), (110.0, machine), (100.0, part)] {
                let down = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(vec2(width, 18.0), down, |ui| {
                    ui.set_width(width);
                    let font = theme::regular(theme::SMALL);
                    let tone = (word != machine).then_some(Tone::Plain);
                    kit::text(ui, word, font, tone);
                });
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| ui.add(words));
        });
    });
    let around = app.logs.around.as_ref();
    if around.is_some_and(|around| around.key == entry.key) {
        // The one that is looked around.
        let stroke = eframe::egui::Stroke::new(3.0, Palette::of(ui).accent);
        let rect = response.rect;
        ui.painter().vline(rect.left(), rect.y_range(), stroke);
    }
    if app.logs.reveal.as_ref() == Some(&entry.key) {
        app.logs.reveal = None;
        ui.scroll_to_rect(response.rect, Some(Align::Center));
    }
    if response.clicked() {
        app.logs.list_mut().chosen = (!is_open).then(|| entry.key.clone());
    }
    if is_open {
        kit::indented(ui, 32.0, |ui| more(app, ui, entry));
    }
}

fn more(app: &mut App, ui: &mut Ui, entry: &Entry) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let record = &entry.record;
    let why = match record.why.is_empty() {
        true => words::NOT_KNOWN.to_owned(),
        false => text::clean(&record.why),
    };
    kit::note(ui, format!("Why: {why}"));
    kit::note(ui, format!("What to do: {}", words::fix(entry)));
    let code =
        (!record.code.is_empty()).then(|| format!("Code {}", text::one_line(&record.code, 60)));
    let peer = record.peer.as_ref().map(|peer| format!("About {peer}"));
    let room = record.room.as_ref().map(|room| format!("Room {room}"));
    let facts = [Some(text::exact(entry.at)), code, peer, room];
    kit::small(
        ui,
        facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
    );
    ui.horizontal_wrapped(|ui| {
        let around = Button::new("What happened around it").icon(icons::CLOCK);
        if app.logs.around.is_none() && ui.add(around).clicked() {
            app.show_around(entry);
        }
        let copy = Button::new("Copy for an agent").icon(icons::COPY);
        if ui.add(copy).clicked() {
            ui.ctx().copy_text(words::for_agent(entry));
            app.notices.done("Copied for an agent".into(), None);
        }
    });
    if app.model.status.as_ref().is_some_and(|one| one.log_closed) {
        let words = "Agents may not read the log. So an agent gets only this text. You can change \
                     that in the settings.";
        kit::note(ui, words);
    }
    ui.add_space(10.0);
}
