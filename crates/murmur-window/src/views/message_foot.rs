//! What stands below a message: when it was, how far it got, and what can be done
//! about that.

use eframe::egui::{
    Align, Label, Layout, Popup, RichText, Role, Sense, Ui, Vec2, WidgetInfo, pos2,
};
use murmur_proto::EntryId;

use super::{
    message::Wish,
    message_between as between,
    painted::{self, Goes},
    ways::{self, Way},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Entry as Choice},
    look::Look,
    text,
    theme::{self, Palette, Tone},
    threads::Entry,
};

/// More recipients than this are summed up by state.
const LISTED: usize = 4;
/// So many links of a message are in its menu, for a hand without a mouse.
const LINKS: usize = 5;

/// A state in words, with what it means, and for a tip whose it is.
struct State {
    look: Look,
    word: String,
    tip: String,
    about: &'static str,
}

pub fn show(
    app: &App,
    ui: &mut Ui,
    entry: &Entry,
    is_mine: bool,
    is_here: bool,
    wish: &mut Option<Wish>,
) {
    let many = entry.copies.len() > LISTED;
    let each = !many || app.talk.expanded.contains(&entry.id());
    let mut states = match each {
        true => by_copy(app, entry),
        false => by_state(app, entry),
    };
    let bad = states.iter().find(|state| state.look.tone == Tone::Bad);
    let why = bad.map(|state| state.about);
    let time = entry.item.timestamp.millis;
    let line = match is_mine {
        true => Layout::right_to_left(Align::Center),
        false => Layout::left_to_right(Align::Center),
    };
    let width = ui.available_width();
    // A finger may also press a little above and below the line.
    let height = theme::pressable(ui, 28.0);
    let over = (height - 28.0) / 2.0;
    ui.add_space(-over);
    let line = line.with_main_wrap(true);
    ui.allocate_ui_with_layout(Vec2::new(width, height), line, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
        let clock = |ui: &mut Ui| {
            kit::faint(ui, text::clock(time)).on_hover_text(text::exact(time));
        };
        let totals = |ui: &mut Ui, wish: &mut Option<Wish>| {
            let label = if each {
                "Show totals"
            } else {
                "Show each agent"
            };
            if many && ui.add(Button::new(label).small()).clicked() {
                *wish = Some(Wish::Expand(entry.id()));
            }
        };
        // At the right the last one comes first.
        if is_mine {
            more(app, ui, entry, is_here, wish);
            totals(ui, wish);
            states.reverse();
            states.iter().for_each(|state| badge(ui, state));
            clock(ui);
        } else {
            clock(ui);
            states.iter().for_each(|state| badge(ui, state));
            totals(ui, wish);
            more(app, ui, entry, is_here, wish);
        }
    });
    ui.add_space(-over);
    let side = match is_mine {
        true => Layout::top_down(Align::Max),
        false => Layout::top_down(Align::Min),
    };
    if let Some(why) = why {
        ui.with_layout(side, |ui| {
            let words = RichText::new(why).font(theme::regular(theme::SMALL));
            ui.add(Label::new(words.color(Palette::of(ui).soft)).wrap());
        });
    }
    open_ways(app, ui, entry, is_mine, wish);
}

fn badge(ui: &mut Ui, state: &State) {
    let tone = match state.look.tone {
        Tone::Plain => Palette::of(ui).faint,
        tone => Palette::of(ui).tone(tone),
    };
    let glyph = state.look.icon.to_owned();
    let glyph = ui
        .painter()
        .layout_no_wrap(glyph, theme::icon(theme::ICON_SMALL), tone);
    let words = theme::regular(theme::SMALL);
    let words = ui.painter().layout_no_wrap(state.word.clone(), words, tone);
    // The line can run to the left, so the size has to be known first.
    let start = glyph.size().x + 4.0;
    let size = Vec2::new(start + words.size().x, words.size().y.max(glyph.size().y));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let middle = |height: f32| rect.center().y - height / 2.0;
    let painter = ui.painter();
    painter.galley(
        pos2(rect.left(), middle(glyph.size().y)),
        glyph.clone(),
        tone,
    );
    let place = pos2(rect.left() + start, middle(words.size().y));
    painter.galley(place, words, tone);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &state.word));
    response.on_hover_text(&state.tip);
}

fn by_copy(app: &App, entry: &Entry) -> Vec<State> {
    let states = entry.copies.iter().filter_map(|copy| {
        let (look, about) = ways::mark(app, entry, copy)?;
        let word = match entry.copies.len() {
            1 => look.word.to_string(),
            _ => format!("{}: {}", app.model.words(&copy.to), look.word),
        };
        let tip = format!("{}. {about}", copy.to);
        Some(State {
            look,
            word,
            tip,
            about,
        })
    });
    states.collect()
}

fn by_state(app: &App, entry: &Entry) -> Vec<State> {
    let mut counts: Vec<(Look, &'static str, usize)> = Vec::new();
    for copy in &entry.copies {
        let Some((look, about)) = ways::mark(app, entry, copy) else {
            continue;
        };
        let known = counts.iter_mut().find(|(one, ..)| one.word == look.word);
        match known {
            Some((.., count)) => *count += 1,
            None => counts.push((look, about, 1)),
        }
    }
    let state = |(look, about, count): (Look, &'static str, usize)| State {
        word: format!("{count} {}", look.word.to_lowercase()),
        tip: about.to_owned(),
        look,
        about,
    };
    counts.into_iter().map(state).collect()
}

/// The words below a message that waits or failed.
fn open_ways(app: &App, ui: &mut Ui, entry: &Entry, is_mine: bool, wish: &mut Option<Wish>) {
    let mut open = ways::open(app, entry);
    if open.is_empty() {
        return;
    }
    let busy = app.is_busy_with(entry.id()).then_some("It is on its way");
    let blocked = app.model.blocked().or(busy);
    let through = ways::through(app, entry);
    let line = match is_mine {
        true => {
            open.reverse();
            Layout::right_to_left(Align::Center)
        }
        false => Layout::left_to_right(Align::Center),
    };
    let height = theme::pressable(ui, 32.0);
    let size = Vec2::new(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, line, |ui| {
        for way in open {
            let label = match (way, &through) {
                (Way::Through, Some(agent)) => {
                    format!("Send through {}", app.model.words(agent))
                }
                (way, _) => name(way).to_owned(),
            };
            let mut button = Button::new(&label).small().blocked(blocked);
            if matches!(way, Way::Again | Way::Through) {
                button = button.icon(icons::ARROWS_CLOCKWISE);
            }
            if ui.add(button).clicked() {
                *wish = Some(Wish::Way(entry.id(), way));
            }
        }
    });
}

const fn name(way: Way) -> &'static str {
    match way {
        Way::Reply => "Reply",
        Way::Copy => "Copy",
        Way::Edit => "Edit",
        Way::TakeBack => "Take back",
        Way::Again => "Send again",
        Way::Through => "Send through its agent",
    }
}

const fn glyph(way: Way) -> &'static str {
    match way {
        Way::Reply => icons::ARROW_BEND_UP_LEFT,
        Way::Copy => icons::COPY,
        Way::Edit => icons::PENCIL_SIMPLE,
        Way::TakeBack => icons::X,
        Way::Again | Way::Through => icons::ARROWS_CLOCKWISE,
    }
}

/// Reply, and all that can be done. It shows where one is, and is otherwise only
/// in the way.
fn more(app: &App, ui: &mut Ui, entry: &Entry, is_here: bool, wish: &mut Option<Wish>) {
    let id: EntryId = entry.id();
    let mut has_focus = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let open = |ui: &mut Ui| {
            let button = Button::new("More for this message").tip("More (M)");
            let button = button.icon(icons::DOTS_THREE_VERTICAL).small().icon_only();
            ui.push_id("more", |ui| ui.add(button)).inner
        };
        // An open menu keeps its button.
        let menu = ui.scope_id().with("open");
        let was_open = ui.data(|data| data.get_temp(menu)).unwrap_or(false);
        // A finger never rests on a message, so it is always there. Reply is in it.
        let is_small = theme::is_small(ui);
        if !is_here && !was_open && !is_small {
            ui.set_opacity(0.0);
        }
        let more = open(ui);
        has_focus = more.has_focus();
        if !is_small && !is_closed(app) {
            let reply = Button::new("Reply").tip("Reply (R)").small().icon_only();
            let reply = ui.add(reply.icon(icons::ARROW_BEND_UP_LEFT));
            if reply.clicked() {
                *wish = Some(Wish::Way(id, Way::Reply));
            }
            has_focus |= reply.has_focus();
        }
        if !ui.is_visible() {
            return;
        }
        let popup = Popup::default_response_id(&more);
        if app.talk.more == Some(id) {
            Popup::open_id(ui.ctx(), popup);
        }
        let is_open = Popup::is_id_open(ui.ctx(), popup);
        ui.data_mut(|data| data.insert_temp(menu, is_open));
        // The menu itself takes the click that opens it, so it has to be there then.
        let is_open = is_open || more.clicked() || app.talk.more == Some(id);
        if let Some(chosen) = is_open.then(|| choices(app, &more, entry)).flatten() {
            *wish = Some(chosen);
        }
    });
    if has_focus && !is_here {
        ui.ctx().request_repaint();
    }
}

/// Whether nothing can be written in the open chat.
fn is_closed(app: &App) -> bool {
    let with = app.talk.selected.as_ref();
    with.is_some_and(|with| app.model.is_gone(with))
}

fn choices(app: &App, open: &eframe::egui::Response, entry: &Entry) -> Option<Wish> {
    let busy = app.is_busy_with(entry.id()).then_some("It is on its way");
    let blocked = app.model.blocked().or(busy);
    let mut ways = vec![(Way::Copy, "Y")];
    if !is_closed(app) {
        ways.insert(0, (Way::Reply, "R"));
    }
    let is_aside = entry.subagent.is_some();
    let waits = !ways::waiting(entry).is_empty();
    let has_failed = !ways::failed(app, entry).is_empty();
    if ways::fits(app, entry, Way::Edit) {
        ways.push((Way::Edit, "E"));
    }
    if waits {
        ways.push((Way::TakeBack, "Its agent does not get it"));
    }
    if has_failed && !is_aside {
        ways.push((Way::Again, ""));
    }
    let message = entry.message()?;
    let blocks = crate::format::read(text::start(&message.text, 20_000));
    let mut links = painted::links(&blocks);
    links.truncate(LINKS);
    let names: Vec<_> = links
        .iter()
        .map(|to| format!("Open {}", text::one_line(painted::host(to), 60)))
        .collect();
    let mut list: Vec<_> = ways
        .iter()
        .map(|(way, about)| Choice {
            glyph: glyph(*way),
            name: name(*way),
            about,
            blocked: match way {
                Way::Reply => None,
                Way::Copy => (!ways::fits(app, entry, Way::Copy)).then_some("It has no text"),
                _ => blocked,
            },
        })
        .collect();
    list.extend(names.iter().zip(&links).map(|(name, to)| Choice {
        glyph: icons::CARET_RIGHT,
        name,
        about: to,
        blocked: None,
    }));
    let other = app.talk.selected.as_ref();
    let other = other.and_then(|with| between::across(app, with, entry));
    let there = other.as_ref().map(|(with, _)| {
        let whose = app.model.words_of(with);
        format!("See it in the chat of {whose}")
    });
    list.extend(there.iter().map(|name| Choice {
        glyph: icons::CHAT_TEXT,
        name,
        about: "",
        blocked: None,
    }));
    let chosen = kit::actions(open, &list)?;
    if chosen == ways.len() + links.len() {
        return other.map(|(with, id)| Wish::Across(with, id));
    }
    Some(match ways.get(chosen) {
        Some((way, _)) => Wish::Way(entry.id(), *way),
        None => Wish::Go(Goes::Web(links.get(chosen - ways.len())?.clone())),
    })
}
