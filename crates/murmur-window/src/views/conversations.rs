//! Messages by agent and group, with the list of conversations beside them.

use std::collections::HashSet;

use eframe::egui::{Align, Id, Layout, Ui, UiBuilder};
use murmur_core::Recipient;

use super::{
    composer, find_here,
    joining::{self, Missing},
    messages, other_side,
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, Row, icon_button, marks::Place, row},
    look, people, text,
    theme::{self, Palette, Tone},
    whose::Named,
};

/// Below this width the list and the messages are shown one at a time.
pub const SPLIT: f32 = 620.0;

/// A list with more entries than this has a field to search in it.
const SHORT: usize = 12;
/// The height of a conversation in the list, and the space below it.
const HEIGHT: f32 = 50.0;
const BETWEEN: f32 = 8.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let split = app.is_split();
    if split && app.talk.selected.is_none() {
        // The most recent conversation is the likely one.
        let mut threads = app.model.sorted.threads.iter().map(|t| &t.with);
        let latest =
            threads.find(|with| !app.model.is_removed(with) && !app.model.is_taken_away(with));
        app.talk.selected = latest.cloned();
    }
    let Some(with) = app.talk.selected.clone() else {
        return if split {
            beside(app, ui, |app, ui| nothing(app, ui));
        } else {
            list(app, ui, false);
        };
    };
    match split {
        true => beside(app, ui, |app, ui| conversation(app, ui, &with, false)),
        false => conversation(app, ui, &with, true),
    }
}

/// The list, and what is open in it.
fn beside(app: &mut App, ui: &mut Ui, open: impl FnOnce(&mut App, &mut Ui)) {
    let gap = if theme::is_narrow(ui.ctx()) {
        16.0
    } else {
        24.0
    };
    let whole = ui.available_rect_before_wrap();
    let width = (whole.width() * 0.3).clamp(240.0, 340.0);
    let down = Layout::top_down(Align::Min);
    let mut left = whole;
    left.set_width(width);
    let mut right = whole;
    right.min.x = left.max.x + gap;
    let part = |place, name: &str| {
        let part = UiBuilder::new().id_salt(name).max_rect(place);
        part.layout(down)
    };
    ui.scope_builder(part(left, "list"), |ui| list(app, ui, true));
    ui.scope_builder(part(right, "open"), |ui| open(app, ui));
}

fn nothing(app: &App, ui: &mut Ui) {
    let help = if app.model.agents().next().is_none() {
        "You can write the first one as soon as an agent has joined."
    } else {
        "To write the first one, choose an agent or group. Messages between agents appear here \
         too."
    };
    kit::empty(ui, icons::CHAT_TEXT, "No messages yet", help);
}

/// A line in the list.
enum Line {
    With(Recipient),
    /// Opens and closes what follows it: those of whom only messages are left.
    Removed(usize),
}

/// Everybody that is in the list right now, in its order.
pub fn listed(app: &App) -> Vec<Recipient> {
    let lines = lines(app).into_iter();
    let with = lines.filter_map(|line| match line {
        Line::With(with) => Some(with),
        Line::Removed(_) => None,
    });
    with.collect()
}

/// Conversations with messages first, then everybody else. At the end those
/// whose agent or group does not exist any more.
fn lines(app: &App) -> Vec<Line> {
    let model = &app.model;
    let mut all: Vec<_> = model.sorted.threads.iter().map(|t| &t.with).collect();
    let known: HashSet<_> = all.iter().copied().collect();
    let others = model.recipients();
    all.extend(others.iter().filter(|with| !known.contains(with)));
    all.retain(|with| !model.is_taken_away(with));
    let filter = app.talk.filter.trim().to_lowercase();
    if !filter.is_empty() {
        all.retain(|with| {
            with.to_string().contains(&filter)
                || model.title_of(with).to_lowercase().contains(&filter)
        });
    }
    let (removed, present): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|with| model.is_removed(with));
    let line = |with: &Recipient| Line::With(with.clone());
    let mut lines: Vec<_> = present.into_iter().map(line).collect();
    if !removed.is_empty() {
        lines.push(Line::Removed(removed.len()));
        if app.talk.with_removed {
            lines.extend(removed.into_iter().map(line));
        }
    }
    lines
}

fn list(app: &mut App, ui: &mut Ui, split: bool) {
    super::header(app, ui, "Chats", "", |app, ui| {
        // Beside the messages there is no room for the word.
        let icon_only = split || theme::is_small(ui);
        super::overview::new_message(app, ui, icon_only);
    });
    let all = lines(app);
    // A small window needs the room for the list, as long as that is short.
    if !theme::is_small(ui) || !app.talk.filter.is_empty() || all.len() > SHORT {
        let field = Field::new("conversation filter", "Find by name")
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut app.talk.filter);
        app.asked
            .searches(ui, &field, app.talk.filter.chars().count());
    }
    let has_removed = all.iter().any(|line| matches!(line, Line::Removed(_)));
    let missing = joining::missing(&app.model, &app.talk.filter, &listed(app));
    // What was looked for may be among the removed ones.
    let missing = missing.filter(|missing| !has_removed || *missing != Missing::Name);
    if let Some(missing) = missing {
        joining::explain(ui, &missing, &joining::command(&app.model));
    }
    if all.is_empty() {
        return;
    }
    let chosen = all.iter().position(
        |line| matches!(line, Line::With(with) if Some(with) == app.talk.selected.as_ref()),
    );
    let reveal = chosen.filter(|_| std::mem::take(&mut app.talk.reveal));
    let mut opened = None;
    let mut turned = false;
    kit::marks::within(ui, Place::List, |ui| {
        ui.spacing_mut().item_spacing.y = BETWEEN;
        kit::rows(
            ui,
            "conversations",
            (HEIGHT, all.len()),
            reveal,
            |ui, index| match &all[index] {
                Line::With(with) => {
                    if item(app, ui, with) {
                        opened = Some(with.clone());
                    }
                }
                Line::Removed(count) => turned |= removed(app, ui, *count),
            },
        );
    });
    app.talk.with_removed ^= turned;
    if let Some(with) = opened {
        app.open(with);
    }
}

/// One closed line for all that are not there any more.
fn removed(app: &App, ui: &mut Ui, count: usize) -> bool {
    let title = format!("Removed agents ({count})");
    let line = Row {
        id: Id::unique("removed agents"),
        height: HEIGHT,
        selected: false,
        bleed: 0.0,
        name: &title,
    };
    let about = match app.talk.with_removed {
        true => "Close the list",
        false => "Their messages are still here",
    };
    let shown = row(ui, &line, |ui| {
        kit::icon(ui, icons::CARET_UP_DOWN, theme::ICON_LIST, Tone::Plain);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add_space(6.0);
            kit::text(ui, &title, theme::medium(theme::BODY), None);
            kit::faint(ui, about);
        });
    });
    shown.clicked()
}

fn item(app: &App, ui: &mut Ui, with: &Recipient) -> bool {
    let title = app.model.title_of(with);
    let last = app.model.sorted.thread(with).and_then(|t| t.entries.last());
    let draft = app.talk.drafts.get(with).filter(|draft| !draft.is_empty());
    let preview = match (draft, last) {
        (Some(draft), _) => match text::one_line(&draft.text, 80) {
            words if words.is_empty() => {
                let files = text::plural(draft.files.len() as u64, "file", "files");
                format!("Draft: {files}")
            }
            words => format!("Draft: {words}"),
        },
        (None, Some(entry)) => entry.message().map_or_else(String::new, |message| {
            let who = match app.model.names.author(&entry.item, message) {
                None => format!(
                    "{}: ",
                    people::author(&entry.item).unwrap_or_else(|| people::own_author(&entry.item))
                ),
                Some(author) if matches!(with, Recipient::Agent(here) if *here == author) => {
                    String::new()
                }
                Some(author) => format!("{}: ", app.model.words(&author)),
            };
            let body = match text::plain_line(&message.text, 80) {
                body if body.is_empty() => {
                    text::plural(message.attachments.len() as u64, "file", "files")
                }
                body => body,
            };
            let aside = if entry.subagent.is_some() {
                "To a subagent: "
            } else {
                ""
            };
            format!("{who}{aside}{body}")
        }),
        (None, None) => "No messages yet".into(),
    };
    let is_read =
        app.talk.selected.as_ref() == Some(with) && app.is_split() && !app.talk.layout.is_away;
    let news = if is_read { 0 } else { app.unread(with).1 };
    let name = match news {
        0 => format!("{title}, {with}"),
        news => format!("{title}, {with}, {news} new"),
    };
    let line = Row {
        id: Id::unique(("conversation", with)),
        height: HEIGHT,
        selected: app.talk.selected.as_ref() == Some(with),
        bleed: 0.0,
        name: &name,
    };
    let named = match with {
        Recipient::Agent(who) => app.model.named(who),
        Recipient::Group(_) => Named { title, place: None },
    };
    // A whole address takes too much room from the title, and on a small window
    // every machine does. They go before the message then.
    let is_below = !named.is_address()
        && named
            .place
            .as_ref()
            .is_some_and(|place| place.agent.is_some() || theme::is_small(ui));
    row(ui, &line, |ui| {
        let (glyph, tone) = glyph(app, with);
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                kit::right(ui, |ui| {
                    if let Some(entry) = last {
                        let time = entry.item.timestamp.millis;
                        kit::faint(ui, text::when(time, text::now()));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| match is_below {
                        true => {
                            kit::text(ui, &named.title, theme::medium(theme::BODY), None);
                        }
                        false => {
                            kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
                        }
                    });
                });
            });
            ui.horizontal(|ui| {
                if let Some(place) = named.place.as_ref().filter(|_| is_below) {
                    kit::place_mark(ui, place);
                }
                kit::right(ui, |ui| {
                    if news > 0 {
                        let count = if news > 99 {
                            "99+".into()
                        } else {
                            news.to_string()
                        };
                        let p = Palette::of(ui);
                        kit::count(ui, &count, p.page, p.accent);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        kit::faint(ui, preview);
                    });
                });
            });
        });
    })
    .on_hover_text(name.as_str())
    .clicked()
}

pub fn glyph(app: &App, with: &Recipient) -> (&'static str, Tone) {
    match with {
        Recipient::Group(_) => (icons::USERS_THREE, Tone::Plain),
        Recipient::Agent(address) => match app.model.agent(address) {
            Some((machine, agent)) => {
                let look = look::agent_of(machine, agent);
                (look.icon, look.tone)
            }
            None => (icons::ROBOT, Tone::Plain),
        },
    }
}

fn conversation(app: &mut App, ui: &mut Ui, with: &Recipient, alone: bool) {
    kit::controls(ui, |ui| {
        if alone && icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            // The buttons have their own room for a finger. The title needs the rest.
            if theme::is_small(ui) {
                ui.spacing_mut().item_spacing.x = 0.0;
            }
            other_side::menu(app, ui, with);
            if let Recipient::Agent(agent) = with
                && app.model.agent(agent).is_some()
            {
                let name = format!("See the work of {}", app.model.words(agent));
                let work = Button::new("Its work").named(&name).icon(icons::WRENCH);
                let mut work = work.tip("What it did (V)");
                if alone || theme::is_narrow(ui.ctx()) {
                    work = work.icon_only();
                }
                if ui.add(work).clicked() {
                    app.open_agent(agent.clone());
                }
            }
            let find = Button::new("Search in this chat").icon(icons::MAGNIFYING_GLASS);
            if ui.add(find.tip("Search here (F)").icon_only()).clicked() {
                find_here::open(app);
            }
            let is_small = theme::is_small(ui);
            if !is_small {
                other_side::about(app, ui, with);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let named = match with {
                    // Where the list is hidden, the address is in the line below.
                    Recipient::Agent(who) if alone || theme::is_narrow(ui.ctx()) => {
                        app.model.named(who)
                    }
                    Recipient::Agent(who) => app.model.named_fully(who),
                    Recipient::Group(_) => Named {
                        title: with.to_string(),
                        place: None,
                    },
                };
                if is_small {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    other_side::title(app, ui, with, &named);
                    return;
                }
                kit::agent_name(ui, &named, theme::bold(theme::TITLE), "")
                    .on_hover_text(&named.title);
            });
        });
    });
    // A phone has room for the messages only. The page of the agent tells the rest.
    if !theme::is_small(ui) {
        other_side::whereabouts(app, ui, with, alone);
    }
    kit::foot(ui, "composer", |ui| composer::show(app, ui, with));
    find_here::show(app, ui, with);
    messages::show(app, ui, with);
}
