//! What an agent exchanged with the Human and with other agents.

use eframe::egui::Ui;
use murmur_core::{Address, Recipient};
use murmur_proto::Delivery;

use super::{
    message, painted,
    work_entry::{Wish, title},
    work_lines::{Line, Lines, What, secret, stamp, stamp_of},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    look, people, text,
    theme::{self, Actor, Tone},
    work::talks::{Said, Talk},
};

/// Longer texts are cut until they are opened.
const EXCERPT: usize = 320;
/// From this width on, the names of both sides fit in one line.
const BESIDE: f32 = 520.0;

pub fn lines(app: &App, _who: &Address) -> Lines {
    let mut lines = Lines::default();
    let work = &app.work;
    let talks = &work.talks;
    let Some(track) = work.track(&None) else {
        return lines;
    };
    let mut push = |key: &str, stamp: u64, what| lines.push(key.to_owned(), &[], stamp, what);
    let all = talks.merged(track);
    let hidden = all.len().saturating_sub(work.shown);
    let has_more = hidden > 0 || !talks.is_complete;
    if has_more {
        let is_button = talks.failure.is_some();
        push("more", 0, What::EarlierTalks { is_button });
    }
    if !track.is_loaded {
        let text = "Only what went through murmur. What was typed in its terminal cannot be read \
                    here now.";
        push("typed", 0, What::Faint(text.into()));
    }
    // From here on the prompts of the terminal are known.
    let first = track.pieces.first().filter(|_| track.older.is_some());
    let mut first = first.map(|piece| piece.entry.at.unwrap_or_default());
    let typed_from = || What::TypedFrom {
        is_busy: track.is_busy,
    };
    for line in all.into_iter().skip(hidden) {
        let (at, key, stamp, what) = match line {
            Said::Message(place) => {
                let item = &talks.all[place].entry.item;
                let key = format!("talk {:?} {}", item.id.author, item.id.sequence);
                let stamp = stamp(work.opened.contains(&key));
                (item.timestamp.millis, key, stamp, What::Talk(place))
            }
            Said::Prompt(place) => {
                let piece = &track.pieces[place];
                let is_open = work.opened.contains(&secret(piece));
                let stamp = stamp_of(piece, is_open);
                let at = piece.entry.at.unwrap_or_default();
                (at, piece.key.clone(), stamp, What::Prompt(place))
            }
        };
        if first.is_some_and(|first| at >= first) {
            first = None;
            push("typed from", 0, typed_from());
        }
        push(&key, stamp, what);
    }
    if first.is_some() {
        push("typed from", 0, typed_from());
    }
    if lines.all.is_empty() {
        lines.push("nothing".into(), &[], 0, What::Faint("Nothing yet.".into()));
    }
    if let Some((failure, _)) = &talks.failure {
        let text = format!("Not up to date: {}. Fix: {}", failure.message, failure.fix);
        lines.push("failure".into(), &[], stamp(&text), What::Warn(text));
    }
    lines.has_more = has_more;
    lines
}

/// Whose a message is, seen from the agent it is shown for.
fn actor(who: &Address, talk: &Talk) -> Actor {
    match &talk.author {
        _ if talk.entry.item.other_human.is_some() => Actor::Guest,
        None => Actor::Human,
        Some(author) if author == who => Actor::Agent,
        Some(_) => Actor::Peer,
    }
}

/// One message: from whom, to whom, and its start.
pub fn talk(
    app: &App,
    ui: &mut Ui,
    who: &Address,
    line: &Line,
    place: usize,
    wish: &mut Option<Wish>,
) {
    let Some(talk) = app.work.talks.all.get(place) else {
        return;
    };
    let Some(message) = talk.entry.message() else {
        return;
    };
    let item = &talk.entry.item;
    let human = people::author(item);
    let actor = actor(who, talk);
    let name = match &talk.author {
        Some(author) if author == who => app.model.title(author),
        Some(author) => app.model.words(author),
        None => human.unwrap_or_else(|| people::own_author(item)),
    };
    let by = app.model.look_of_writer(item, talk.author.as_ref());
    let mine = (actor == Actor::Human).then_some((by.whose, message.text.as_str()));
    let is_named = message.group.is_some() || talk.to != *who;
    let is_below = is_named && ui.available_width() < BESIDE;
    message::said(ui, mine, |ui| {
        title(ui, by.whose, &name, Some(item.timestamp.millis), |ui| {
            if talk.author.is_some() {
                kit::owner_mark(ui, &by);
            }
            state(app, ui, talk);
            if !is_below {
                route(app, ui, who, talk);
            }
        });
        if is_below {
            kit::line(ui, 20.0, |ui| route(app, ui, who, talk));
        }
        let is_open = app.work.opened.contains(&line.key);
        let limit = if is_open { usize::MAX } else { EXCERPT };
        let (mut body, is_cut) = text::excerpt(&message.text, limit);
        if is_cut {
            body.push('…');
        }
        if !body.trim().is_empty()
            && let Some(goes) = painted::show(app, ui, &body, "")
        {
            *wish = Some(Wish::Go(goes));
        }
        if is_cut || is_open {
            let label = if is_open { "Show less" } else { "Show all" };
            if ui.add(Button::new(label).small()).clicked() {
                *wish = Some(Wish::Toggle(line.key.clone()));
            }
        }
        if !message.attachments.is_empty() {
            let files = message.attachments.iter().map(look::attachment);
            let files = files.collect::<Vec<_>>().join(" · ");
            kit::line(ui, 18.0, |ui| {
                kit::icon(ui, icons::PAPERCLIP, theme::ICON_SMALL, Tone::Plain);
                kit::faint(ui, files);
            });
        }
    });
}

/// How far it got, if it has not arrived.
fn state(app: &App, ui: &mut Ui, talk: &Talk) {
    if let [copy] = talk.entry.copies.as_slice()
        && let Some(state) = copy.state.filter(|state| *state != Delivery::Delivered)
    {
        let (look, about) = app.model.delivery(state, &copy.to);
        kit::badge(ui, look.icon, &look.word, look.tone).on_hover_text(about);
    }
}

/// To whom it went, in the look of that one.
fn route(app: &App, ui: &mut Ui, who: &Address, talk: &Talk) {
    let Some(message) = talk.entry.message() else {
        return;
    };
    let to = &talk.to;
    if talk.author.as_ref() == Some(to) {
        let route = if talk.asks { "asks you" } else { "to you" };
        let font = theme::regular(theme::SMALL);
        kit::text(ui, route, font, Some(Tone::Plain));
        return;
    }
    let with = match &message.group {
        Some(group) => Recipient::Group(group.clone()),
        None if to == who => {
            if talk.author.is_none() {
                kit::faint(ui, format!("on {}", talk.entry.item.machine));
            }
            return;
        }
        None => Recipient::Agent(to.clone()),
    };
    kit::faint(ui, "to");
    let whose = app.model.look_with(&with).whose;
    kit::who_mark(ui, whose, &app.model.words_of(&with));
}
