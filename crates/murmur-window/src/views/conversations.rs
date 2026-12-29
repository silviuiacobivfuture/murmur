//! Messages by agent and team, with the list of conversations beside them.

use std::collections::HashSet;

use eframe::egui::{self, Align, Id, Layout, Panel, Ui, UiBuilder};
use murmur_core::Recipient;

use super::{
    composer,
    joining::{self, Missing},
    messages,
};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Field, Row, icon_button, marks::Place, row},
    look, people, text,
    theme::{self, Tone},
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
        let latest = threads.find(|with| !app.model.is_removed(with));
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
        "Choose an agent or team to write the first one. Messages between agents appear here too."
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
/// whose agent or team does not exist any more.
fn lines(app: &App) -> Vec<Line> {
    let model = &app.model;
    let mut all: Vec<_> = model.sorted.threads.iter().map(|t| &t.with).collect();
    let known: HashSet<_> = all.iter().copied().collect();
    let others = model.recipients();
    all.extend(others.iter().filter(|with| !known.contains(with)));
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
    super::header(app, ui, "Messages", "", |app, ui| {
        // Beside the messages there is no room for the word.
        let icon_only = split || theme::is_small(ui);
        super::overview::new_message(app, ui, icon_only);
    });
    super::parts(app, ui, split);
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
        (Some(draft), _) => format!("Draft: {}", text::one_line(&draft.text, 80)),
        (None, Some(entry)) => entry.message().map_or_else(String::new, |message| {
            let who = match app.model.names.author(&entry.item, message) {
                None => format!(
                    "{}: ",
                    people::author(&entry.item).unwrap_or_else(|| "You".into())
                ),
                Some(author) if matches!(with, Recipient::Agent(here) if *here == author) => {
                    String::new()
                }
                Some(author) => format!("{}: ", app.model.words(&author)),
            };
            let body = match text::one_line(&message.text, 80) {
                body if body.is_empty() => {
                    text::plural(message.attachments.len() as u64, "file", "files")
                }
                body => body,
            };
            format!("{who}{body}")
        }),
        (None, None) => "No messages yet".into(),
    };
    let name = format!("{title}, {with}");
    let line = Row {
        id: Id::unique(("conversation", with)),
        height: HEIGHT,
        selected: app.talk.selected.as_ref() == Some(with),
        bleed: 0.0,
        name: &name,
    };
    let named = match with {
        Recipient::Agent(who) => app.model.named(who),
        Recipient::Team(_) => Named { title, place: None },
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
                kit::faint(ui, preview);
            });
        });
    })
    .on_hover_text(name.as_str())
    .clicked()
}

pub fn glyph(app: &App, with: &Recipient) -> (&'static str, Tone) {
    match with {
        Recipient::Team(_) => (icons::USERS_THREE, Tone::Plain),
        Recipient::Agent(address) => match app.model.agent(address) {
            Some((machine, agent)) => {
                let look = look::agent(agent.status, machine.online);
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
            if let Recipient::Agent(agent) = with
                && app.model.agent(agent).is_some()
            {
                let name = format!("See the work of {}", app.model.words(agent));
                let work = Button::new("Its work").named(&name).icon(icons::WRENCH);
                let mut work = work.tip("What it did (V)");
                if alone {
                    work = work.icon_only();
                }
                if ui.add(work).clicked() {
                    app.open_agent(agent.clone());
                }
            }
            about(app, ui, with);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let named = match with {
                    // Where the list is hidden, the address is in the line below.
                    Recipient::Agent(who) if alone => app.model.named(who),
                    Recipient::Agent(who) => app.model.named_fully(who),
                    Recipient::Team(_) => Named {
                        title: with.to_string(),
                        place: None,
                    },
                };
                kit::agent_name(ui, &named, theme::bold(theme::TITLE), "")
                    .on_hover_text(&named.title);
            });
        });
    });
    whereabouts(app, ui, with, alone);
    Panel::bottom("composer")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().inner_margin(egui::Margin {
            top: 12,
            bottom: if theme::is_small(ui) { 8 } else { 16 },
            ..egui::Margin::ZERO
        }))
        .show(ui, |ui| composer::show(app, ui, with));
    messages::show(app, ui, with);
}

/// What a tooltip in the overview says, for those who have no mouse.
pub fn whereabouts(app: &App, ui: &mut Ui, with: &Recipient, alone: bool) {
    let Recipient::Agent(address) = with else {
        return;
    };
    let mut about = Vec::new();
    let named = app.model.named(address);
    let has_name = named.place.is_some_and(|place| place.agent.is_some());
    if alone && !has_name && named.title != address.agent.as_str() {
        about.push(with.to_string());
    }
    if let Some((machine, agent)) = app.model.agent(address) {
        about.extend(super::overview::place_of(app, address, agent));
        let running = super::fleet::subagents(machine, agent);
        about.extend(running.map(|running| format!("Subagents: {running}")));
    }
    if !about.is_empty() {
        // It belongs to the title.
        ui.add_space(if theme::is_small(ui) { -4.0 } else { -10.0 });
        kit::details(ui, about.join(" · "));
    }
}

/// Who is on the other side right now.
pub fn about(app: &mut App, ui: &mut Ui, with: &Recipient) {
    match with {
        Recipient::Agent(address) => {
            if let Some((machine, agent)) = app.model.agent(address) {
                let look = look::agent(agent.status, machine.online);
                kit::badge(ui, look.icon, &look.word, look.tone);
                people::badge(ui, machine);
            } else {
                kit::badge(ui, icons::WARNING, "Not enabled now", Tone::Warn);
            }
        }
        Recipient::Team(name) => {
            let teams = app.model.status.iter().flat_map(|s| &s.teams);
            let members = teams.filter(|t| t.name == *name).map(|t| t.members.len());
            let label = text::plural(members.sum::<usize>() as u64, "agent", "agents");
            if ui
                .add(Button::new(&label).icon(icons::USERS_THREE))
                .clicked()
            {
                app.go(View::Teams);
            }
        }
    }
}
