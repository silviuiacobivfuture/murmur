//! One subagent: what it did, what the Human wrote to it, and a field to write more.

use eframe::egui::{
    Frame, Id, Key, Label, Layout, Margin, Modifiers, Panel, RichText, TextEdit, Ui, WidgetInfo,
};
use murmur_core::Address;
use murmur_proto::{Delivery, Event, Item, MAX_SUBAGENT_TEXT, SUBAGENT_LINE};

use super::{
    message,
    subagents::{self, One, small},
    work,
    work_entry::Wish,
    work_lines::{Lines, What, stamp},
    work_tree,
};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button},
    starting::Starting,
    text,
    theme::{self, Palette, Tone},
};

/// Something that the Human wrote to it.
pub struct Told {
    text: String,
    at: u64,
    state: Option<Delivery>,
}

fn found(app: &App, who: &Address, id: &str) -> Option<One> {
    let (machine, agent) = app.model.agent(who)?;
    let mut all = subagents::all(machine, agent).into_iter();
    all.find(|one| one.id() == id)
}

pub fn show(app: &mut App, ui: &mut Ui, who: &Address, id: &str) {
    let one = found(app, who, id);
    let is_over = !matches!(one, Some(One::Runs(_)));
    let agent = app.model.words(who);
    let (kind, title) = match &one {
        Some(one) => (one.kind(), one.title()),
        None => ("Subagent".into(), "Subagent".into()),
    };
    let (glyph, tone, state) = match &one {
        Some(one) => {
            let (glyph, tone, _) = one.state();
            (glyph, tone, one.took())
        }
        None => (icons::CIRCLE_DASHED, Tone::Plain, "Ended".into()),
    };
    ui.horizontal_top(|ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(4.0);
            let words = RichText::new(&title).font(theme::bold(theme::PAGE));
            ui.add(Label::new(words).wrap());
            ui.horizontal_wrapped(|ui| {
                kit::badge(ui, glyph, &state, tone);
                small(ui, &format!("{kind} of {agent}"), Tone::Plain);
            });
            if let Some(One::Runs(one)) = &one
                && !one.doing.is_empty()
            {
                let last = format!("Last: {}", text::one_line(&one.doing, 200));
                small(ui, &last, Tone::Plain);
            }
        });
    });
    ui.add_space(12.0);
    if work::cannot_read(app, ui, who) {
        return;
    }
    Panel::bottom("subagent box")
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().inner_margin(Margin {
            top: 12,
            bottom: if theme::is_small(ui) { 8 } else { 16 },
            ..Margin::ZERO
        }))
        .show(ui, |ui| write(app, ui, who, id, is_over));
    work::list(app, ui, who, lines);
}

/// What it did, and then what the Human wrote to it.
fn lines(app: &App, who: &Address) -> Lines {
    let Some(id) = &app.work.subagent else {
        return Lines::default();
    };
    let one = found(app, who, id);
    let name = one.as_ref().map_or("Subagent".into(), One::kind);
    let runs = matches!(one, Some(One::Runs(_)));
    let mut lines = work_tree::of_subagent(app, id, &name, runs);
    let is_bare = app
        .work
        .track(&app.work.subagent)
        .is_some_and(|track| track.is_loaded && track.blocks.is_empty());
    if let Some(One::Ended(one)) = &one
        && is_bare
        && !one.said.is_empty()
    {
        lines.all.clear();
        let said = text::clean(&one.said);
        lines.push("last".into(), &[], 0, What::Faint("Its last words".into()));
        lines.push("said".into(), &[], stamp(&said), What::Note(said));
    }
    for item in app.model.history.oldest_first() {
        if let Some(told) = told(app, item, who, id) {
            let state = told.state.map(|state| format!("{state:?}"));
            let key = format!("told {:?}", item.id);
            lines.push(key, &[], stamp((&told.text, state)), What::Told(told));
        }
    }
    lines
}

fn told(app: &App, item: &Item, who: &Address, id: &str) -> Option<Told> {
    let Event::ToSubagent { message, subagent } = &item.event else {
        return None;
    };
    let is_its = app.model.names.receiver(message) == *who && subagent.read().ok()?.id == id;
    is_its.then(|| Told {
        text: message.text.clone(),
        at: item.timestamp.millis,
        state: item.state,
    })
}

/// Draws one of these messages. Another way is offered when it came too late.
pub fn told_line(app: &App, ui: &mut Ui, who: &Address, told: &Told, wish: &mut Option<Wish>) {
    let agent = app.model.title(who);
    let (glyph, tone, state) = match told.state {
        None => (icons::CLOCK, Tone::Plain, "Sent".to_owned()),
        Some(Delivery::Queued) => (icons::CLOCK, Tone::Plain, "Waits for its machine".into()),
        Some(Delivery::Delivered) => (icons::CHECKS, Tone::Plain, "It has this".into()),
        Some(Delivery::Expired) => (
            icons::WARNING,
            Tone::Warn,
            "It ended before this arrived".into(),
        ),
        Some(Delivery::Rejected) => {
            let words = format!("{agent} takes no messages");
            (icons::PROHIBIT, Tone::Bad, words)
        }
        Some(_) => (
            icons::CLOCK,
            Tone::Plain,
            "Waiting. It gets this at its next tool use".into(),
        ),
    };
    ui.add_space(8.0);
    let widest = format!("{}\n     {state}", told.text);
    message::said(ui, Some(&widest), |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let when = text::when(told.at, text::now());
        small(ui, &format!("You, {when}"), Tone::Plain);
        let words = RichText::new(text::clean(&told.text)).font(theme::regular(theme::BODY));
        ui.add(Label::new(words).wrap());
        kit::badge(ui, glyph, &state, tone);
        if told.state == Some(Delivery::Expired) {
            let through = format!("Send through {}", text::one_line(&agent, 40));
            let through = Button::new(&through).small().blocked(app.model.blocked());
            if ui.add(through).clicked() {
                *wish = Some(Wish::Through(told.text.clone()));
            }
        }
    });
}

/// What counts towards the most that it can get.
fn cost(text: &str) -> usize {
    text.len() + SUBAGENT_LINE * text.split('\n').count()
}

fn write(app: &mut App, ui: &mut Ui, who: &Address, id: &str, is_over: bool) {
    let field = Id::unique("subagent box");
    let agent = text::one_line(&app.model.title(who), 40);
    let mut typed = app.work.told.remove(id).unwrap_or_default();
    let focused = ui.memory(|memory| memory.has_focus(field));
    let pressed = focused
        && app.overlay.is_none()
        && ui.input_mut(|i| i.modifiers.is_none() && i.consume_key(Modifiers::NONE, Key::Enter));
    let is_sending = app.is_pending(|action| {
        matches!(action, Action::Starting(Starting::Tell { draft: Some(draft), .. }) if draft == id)
    });
    let p = Palette::of(ui);
    ui.set_clip_rect(ui.clip_rect().expand(2.0));
    let entry = kit::entry(ui, focused).corner_radius(theme::ROUND);
    let entry = entry.fill(p.card).inner_margin(Margin {
        left: 14,
        right: 10,
        top: 10,
        bottom: 8,
    });
    let hint = match is_over {
        true => format!("Send through {agent}"),
        false => "Write to this subagent".into(),
    };
    let mut is_sent = false;
    entry.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        if is_over {
            let words =
                format!("It is finished. Only {agent} can still reach it, and passes this on.");
            small(ui, &words, Tone::Plain);
        }
        let edit = TextEdit::multiline(&mut typed)
            .id(field)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .hint_text(RichText::new(&hint).color(p.faint))
            .font(theme::regular(theme::written(ui)))
            .desired_width(f32::INFINITY)
            .desired_rows(1)
            .interactive(!is_sending);
        let response = ui.add(edit);
        let name = "Write to this subagent";
        response.widget_info(|| {
            WidgetInfo::labeled(eframe::egui::Role::MultilineTextInput, true, name)
        });
        let cost = cost(&typed);
        let is_long = cost > MAX_SUBAGENT_TEXT;
        let lacks = if is_sending {
            Some("It is being sent")
        } else if typed.trim().is_empty() {
            Some("Write something first")
        } else {
            is_long.then_some("This is too long for a subagent")
        };
        let blocked = app.model.blocked().or(lacks);
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let word = if is_sending { "Sending" } else { "Send" };
                let send = Button::new(word).icon(icons::PAPER_PLANE_RIGHT).primary();
                let clicked = ui.add(send.small().blocked(blocked)).clicked();
                is_sent = blocked.is_none() && (clicked || pressed);
                ui.with_layout(Layout::left_to_right(eframe::egui::Align::Center), |ui| {
                    let (words, tone) = if cost > MAX_SUBAGENT_TEXT * 4 / 5 {
                        let tone = if is_long { Tone::Bad } else { Tone::Plain };
                        (format!("{cost} of {MAX_SUBAGENT_TEXT} bytes"), tone)
                    } else if is_over {
                        (String::new(), Tone::Plain)
                    } else {
                        ("It gets this at its next tool use".into(), Tone::Plain)
                    };
                    kit::text(ui, words, theme::regular(theme::SMALL), Some(tone));
                });
            });
        });
    });
    let text = typed.trim_end().to_owned();
    if !typed.is_empty() {
        app.work.told.insert(id.to_owned(), typed);
    }
    if is_sent {
        app.tell(who.clone(), id.to_owned(), text, is_over);
    }
}
