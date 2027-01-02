//! Messages by agent and group, with the list of conversations beside them.

mod entry;
mod removed;
mod subagents;

use std::collections::HashSet;

use eframe::egui::{Align, Layout, Ui, UiBuilder};
use murmur_core::{Address, Recipient};

use super::{
    agent_acts, composer, find_here,
    joining::{self, Missing},
    map::WaitingAgents,
    messages, other_side, persons, plan, router_talk, shared,
    subagents::One,
    tuning,
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, icon_button, marks::Place},
    look,
    theme::{self, Tone},
    whose::Named,
};

/// Below this width the list and the messages are shown one at a time.
pub const SPLIT: f32 = 620.0;

/// A list with more entries than this has a field to search in it.
const SHORT: usize = 12;
const HEAD: f32 = 34.0;
/// The space below a line of the list.
const BETWEEN: f32 = 4.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let split = app.is_split();
    close_removed(app);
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
pub(super) fn beside(app: &mut App, ui: &mut Ui, open: impl FnOnce(&mut App, &mut Ui)) {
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
        "To write the first one, choose an agent. Messages between agents appear here too."
    };
    kit::empty(ui, icons::CHAT_TEXT, "No messages yet", help);
}

/// A line in the list.
enum Line {
    /// What the lines below it are.
    Head(&'static str),
    With(Recipient),
    /// Opens and closes what follows it: those of whom only messages are left.
    Removed(usize),
    Gone(Recipient),
    /// Opens and closes the subagents of the agent above it.
    Subagents(Address, subagents::Count),
    Subagent(Address, Box<One>),
}

/// Everybody that is in the list right now, in its order.
pub fn listed(app: &App) -> Vec<Recipient> {
    let lines = lines(app).into_iter();
    let with = lines.filter_map(|line| match line {
        Line::With(with) | Line::Gone(with) => Some(with),
        Line::Head(_) | Line::Removed(_) | Line::Subagents(..) | Line::Subagent(..) => None,
    });
    with.collect()
}

/// First the chats that reach several agents at once, then each agent: those with messages
/// before the others. At the end who does not exist any more.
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
                || model.talk_title(with).to_lowercase().contains(&filter)
        });
    }
    let (removed, present): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|with| model.is_removed(with));
    let (several, single): (Vec<_>, Vec<_>) = present
        .into_iter()
        .cloned()
        .partition(|with| matches!(with, Recipient::Group(_)));
    let mut lines = Vec::new();
    if !several.is_empty() {
        lines.push(Line::Head("To several agents"));
        lines.extend(several.into_iter().map(Line::With));
        if !single.is_empty() {
            lines.push(Line::Head("Agents"));
        }
    }
    for with in single {
        lines.push(Line::With(with.clone()));
        subagents::below(app, &with, &mut lines);
    }
    if !removed.is_empty() {
        lines.push(Line::Removed(removed.len()));
        if app.talk.with_removed {
            lines.extend(removed.into_iter().cloned().map(Line::Gone));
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
    // What was gone to must be seen.
    let selected = app.talk.selected.as_ref();
    if app.talk.reveal && selected.is_some_and(|with| app.model.is_removed(with)) {
        app.talk.with_removed = true;
    }
    let all = lines(app);
    // A small window needs the room for the list, as long as that is short.
    if !theme::is_small(ui) || !app.talk.filter.is_empty() || all.len() > SHORT {
        let field = Field::new("conversation filter", "Find by name")
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut app.talk.filter);
        app.asked
            .searches(ui, &field, app.talk.filter.chars().count());
    }
    if app.talk.filter.is_empty() {
        router_talk::part(app, ui);
    }
    shared::places::rows(app, ui, false);
    persons::rows(app, ui);
    let has_removed = all.iter().any(|line| matches!(line, Line::Removed(_)));
    let missing = joining::missing(&app.model, &app.talk.filter, &listed(app));
    // What was looked for may be among the removed ones.
    let missing = missing.filter(|missing| !has_removed || *missing != Missing::Name);
    if let Some(missing) = missing {
        joining::explain(app, ui, &missing);
    }
    if all.is_empty() {
        return;
    }
    let chosen = all.iter().position(
        |line| matches!(line, Line::With(with) | Line::Gone(with) if Some(with) == app.talk.selected.as_ref()),
    );
    let reveal = chosen.filter(|_| std::mem::take(&mut app.talk.reveal));
    let mut opened = None;
    let (mut turned, mut folded, mut subagent) = (false, None, None);
    kit::marks::within(ui, Place::List, |ui| {
        ui.spacing_mut().item_spacing.y = BETWEEN;
        let waiting = WaitingAgents::of(app);
        let heights = all.iter().map(|line| match line {
            Line::Head(_) => HEAD,
            Line::With(_) => entry::HEIGHT,
            Line::Removed(_) => theme::pressable(ui, removed::SWITCH),
            Line::Gone(_) => theme::pressable(ui, removed::HEIGHT),
            Line::Subagents(..) => theme::pressable(ui, subagents::SWITCH),
            Line::Subagent(..) => subagents::HEIGHT,
        });
        let heights: Vec<_> = heights.collect();
        kit::uneven(ui, "conversations", &heights, reveal, |ui, index| {
            let (with, response) = match &all[index] {
                Line::Head(words) => {
                    ui.add_space(HEAD - 22.0);
                    kit::text(ui, *words, theme::medium(theme::SMALL), Some(Tone::Plain));
                    return;
                }
                Line::With(with) => (with, entry::show(app, ui, with, &waiting)),
                Line::Gone(with) => (with, removed::show(app, ui, with)),
                Line::Subagents(who, count) => {
                    if subagents::switch(app, ui, who, count) {
                        folded = Some(who.clone());
                    }
                    return;
                }
                Line::Subagent(who, one) => {
                    if subagents::show(app, ui, who, one) {
                        subagent = Some((who.clone(), one.id().to_owned()));
                    }
                    return;
                }
                Line::Removed(count) => {
                    turned |= removed::switch(app, ui, *count);
                    return;
                }
            };
            if response.clicked() {
                opened = Some(with.clone());
            }
        });
    });
    app.talk.with_removed ^= turned;
    if let Some(who) = folded
        && !app.driving.unfolded.remove(&who)
    {
        app.driving.unfolded.insert(who);
    }
    if let Some((who, id)) = subagent {
        app.open_subagent_of(who, id);
    }
    if let Some(with) = opened {
        app.open(with);
    }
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
            agent_acts::button(app, ui, with);
            // A phone has it in the menu beside.
            if let Some(seat) = app.seat(with).filter(|_| !theme::is_small(ui)) {
                let is_narrow = alone || theme::is_narrow(ui.ctx());
                tuning::button(app, ui, &seat, is_narrow);
            }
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
                        title: app.model.talk_title(with),
                        place: None,
                    },
                };
                if is_small {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    other_side::title(app, ui, with, &named);
                    return;
                }
                let room = other_side::place(app, with);
                let whole = ui.available_width();
                let gap = ui.spacing().item_spacing.x;
                let beside = kit::facts_width(ui, &room).min(whole * 0.4) + gap;
                ui.scope(|ui| {
                    ui.set_max_width((whole - beside).max(0.0));
                    let who = app.model.look_with(with);
                    kit::who_name(ui, &who, &named, theme::bold(theme::TITLE), "")
                        .on_hover_text(&named.title);
                });
                let words: Vec<_> = room.iter().map(|fact| fact.word.as_str()).collect();
                kit::facts(ui, &room, room.len()).on_hover_text(words.join(" · "));
            });
        });
    });
    // A phone has room for the messages only. The page of the agent tells the rest.
    if !theme::is_small(ui) {
        other_side::whereabouts(app, ui, with, alone);
    }
    if let Some(seat) = app.seat(with) {
        plan::gauges(app, ui, &seat);
    }
    kit::foot(ui, "composer", |ui| composer::show(app, ui, with));
    find_here::show(app, ui, with);
    messages::show(app, ui, with);
}

/// Nobody can write in the chat of an agent that was removed, so it does not stay open by
/// itself. It does if the Human opened it after that, or if they had begun to write.
fn close_removed(app: &mut App) {
    let talk = &app.talk;
    let Some(with) = talk.selected.as_ref() else {
        return;
    };
    let draft = talk.drafts.get(with);
    let has_draft = draft.is_some_and(|draft| !draft.is_empty());
    if app.model.is_removed(with) && talk.past.as_ref() != Some(with) && !has_draft {
        app.talk.selected = None;
    }
}
