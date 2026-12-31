//! One message: who wrote it, its text and files, and how far it got.

use eframe::egui::{
    Align, CornerRadius, Frame, Id, Label, Layout, Margin, Rect, RichText, Sense, Ui, UiBuilder,
    Vec2,
};
use murmur_core::{Address, Recipient};
use murmur_proto::{Attachment, EntryId, Message};

use super::waiting::{self, buttons, is_answering};
use crate::{
    app::App,
    herdr, icons,
    kit::{self, Button},
    look::{self, Look},
    people, text,
    theme::{self, Actor, Palette, Tone},
    threads::Entry,
    whose::Named,
};

/// Longer texts are cut until they are expanded.
const EXCERPT: usize = 2_500;
/// More recipients than this are summed up by state.
const LISTED: usize = 4;

/// What the Human asked for on a message.
pub enum Wish {
    Reply(EntryId, String),
    Expand(EntryId),
    Save(Attachment),
    /// Whether these copies may be delivered.
    Answer(Vec<EntryId>, bool),
}

/// What somebody said. The Human's own words, which are in `mine`, lie at the right
/// on a tone, about as wide as they are. An empty text needs all of the room.
pub fn said(ui: &mut Ui, mine: Option<&str>, contents: impl FnOnce(&mut Ui)) -> Rect {
    const LEAST: f32 = 300.0;
    let p = Palette::of(ui);
    let Some(words) = mine else {
        let margin = Margin {
            top: 8,
            bottom: 12,
            ..Margin::ZERO
        };
        return framed(ui, Frame::new().inner_margin(margin), contents);
    };
    let margin = Margin::symmetric(14, 10);
    let all = ui.available_width();
    let widest = all * 0.84;
    let width = match words {
        "" => widest,
        words => {
            let shown: String = words.chars().take(400).collect();
            let font = theme::regular(theme::BODY);
            let inside = widest - margin.sum().x;
            let words = ui.painter().layout(shown, font, p.text, inside);
            (words.size().x + margin.sum().x + 2.0).clamp(LEAST.min(widest), widest)
        }
    };
    let mut place = ui.available_rect_before_wrap();
    place.min.x += all - width;
    let frame = Frame::new()
        .fill(p.page.lerp_to_gamma(p.accent, 0.16))
        .corner_radius(CornerRadius::same(theme::ROUND))
        .inner_margin(margin);
    let down = Layout::top_down(Align::Min);
    let builder = UiBuilder::new().max_rect(place).layout(down);
    ui.scope_builder(builder, |ui| framed(ui, frame, contents))
        .inner
}

fn framed(ui: &mut Ui, frame: Frame, contents: impl FnOnce(&mut Ui)) -> Rect {
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        contents(ui);
    });
    shown.response.rect
}

/// Names a message for the keys.
pub fn mark(id: EntryId) -> Id {
    Id::unique(("message", id))
}

pub fn draw(app: &App, ui: &mut Ui, with: &Recipient, entry: &Entry, wish: &mut Option<Wish>) {
    let Some(message) = entry.message() else {
        return;
    };
    let author = app.model.names.author(&entry.item, message);
    let actor = actor(with, entry, author.as_ref());
    let id = mark(entry.id());
    let mine = (actor == Actor::Human).then_some(match message.attachments.is_empty() {
        true => message.text.as_str(),
        false => "",
    });
    let rect = said(ui, mine, |ui| {
        title(app, ui, with, entry, message, wish);
        if let Some(answered) = message.reply_to {
            quote(app, ui, answered);
        }
        body(app, ui, entry, message, wish);
        for file in &message.attachments {
            attachment(app, ui, file, wish);
        }
        states(app, ui, entry, wish);
        question(app, ui, entry, wish);
    });
    if !ui.is_visible() {
        return;
    }
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    kit::marks::note(ui, id, rect, false);
    kit::focus_ring(ui, &response, theme::ROUND);
}

/// Whether the pointer or the keyboard is on a message.
fn is_marked(ui: &Ui, id: EntryId) -> bool {
    // As it was drawn in the last frame.
    let Some(last) = ui.ctx().read_response(mark(id)) else {
        return false;
    };
    let focused = ui.memory(|memory| memory.focused());
    let inside = focused.and_then(|id| ui.ctx().read_response(id));
    last.has_focus()
        || inside.is_some_and(|inside| last.rect.contains_rect(inside.rect))
        || ui.rect_contains_pointer(last.rect)
}

/// Who wrote a message, seen from the conversation it is shown in.
fn actor(with: &Recipient, entry: &Entry, author: Option<&Address>) -> Actor {
    match (author, with) {
        _ if entry.item.other_human.is_some() => Actor::Guest,
        (None, _) => Actor::Human,
        (Some(author), Recipient::Agent(here)) if author == here => Actor::Agent,
        _ => Actor::Peer,
    }
}

fn title(
    app: &App,
    ui: &mut Ui,
    with: &Recipient,
    entry: &Entry,
    message: &Message,
    wish: &mut Option<Wish>,
) {
    let author = app.model.names.author(&entry.item, message);
    let human = people::author(&entry.item);
    let actor = actor(with, entry, author.as_ref());
    let name = match &author {
        Some(address) => app.model.title(address),
        None => human.clone().unwrap_or_else(|| "You".into()),
    };
    let is_agent = author.is_some();
    // In its own conversation the title above says it already.
    let elsewhere = author
        .as_ref()
        .filter(|author| !matches!(with, Recipient::Agent(here) if here == *author));
    let named = match elsewhere {
        Some(author) => app.model.named(author),
        None => Named {
            title: name,
            place: None,
        },
    };
    let to = app.model.names.receiver(message);
    let route = match (&author, &message.group, with) {
        // An answer to the Human is not addressed to the group.
        (Some(here), Some(_), _) if *here == to => None,
        (_, Some(group), Recipient::Agent(_)) => Some(format!("to @{group}")),
        (Some(_), None, Recipient::Agent(here)) if *here != to => {
            Some(format!("to {}", app.model.words(&to)))
        }
        (None, ..) => Some(format!("on {}", entry.item.machine)),
        _ => None,
    };
    // Beside the time a small window has no room for it.
    let is_below = theme::is_small(ui) && is_agent;
    let is_here = is_marked(ui, entry.id());
    kit::small_controls(ui, |ui| {
        let color = Palette::of(ui).actor(actor);
        kit::icon_in(ui, look::actor(actor), theme::ICON, color);
        kit::right(ui, |ui| {
            let time = entry.item.timestamp.millis;
            kit::faint(ui, text::when(time, text::now())).on_hover_text(text::exact(time));
            let reply = Button::new("Reply").icon(icons::ARROW_BEND_UP_LEFT);
            // It shows where one is, and is otherwise only in the way.
            let reply = ui.scope(|ui| {
                if !is_here {
                    ui.set_opacity(0.0);
                }
                ui.add(reply.small().tip("Reply (R)"))
            });
            let reply = reply.inner;
            if reply.has_focus() && !is_here {
                ui.ctx().request_repaint();
            }
            if reply.clicked() {
                *wish = Some(Wish::Reply(entry.id(), text::one_line(&message.text, 80)));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let shown = kit::agent_name(ui, &named, theme::bold(theme::BODY), "");
                if let Some(address) = author {
                    shown.on_hover_text(address.to_string());
                }
                if let Some(human) = human.filter(|_| is_agent) {
                    kit::guest_badge(ui, &format!("of {human}"));
                }
                if let Some(route) = route.as_ref().filter(|_| !is_below) {
                    kit::faint(ui, route);
                }
            });
        });
    });
    if let Some(route) = route.filter(|_| is_below) {
        ui.add_space(-4.0);
        kit::indented(ui, theme::ICON + 8.0, |ui| kit::faint(ui, route));
    }
}

fn quote(app: &App, ui: &mut Ui, answered: EntryId) {
    let line = match app.model.history.get(answered).map(|item| &item.event) {
        Some(murmur_proto::Event::Message(message)) => text::one_line(&message.text, 120),
        Some(murmur_proto::Event::Answer(answer)) => text::one_line(&answer.text, 120),
        _ => "an earlier message".into(),
    };
    ui.horizontal(|ui| {
        kit::icon(
            ui,
            icons::ARROW_BEND_UP_LEFT,
            theme::ICON_SMALL,
            Tone::Plain,
        );
        kit::faint(ui, line);
    });
}

fn body(app: &App, ui: &mut Ui, entry: &Entry, message: &Message, wish: &mut Option<Wish>) {
    if message.text.trim().is_empty() {
        return;
    }
    let expanded = app.talk.expanded.contains(&entry.id());
    let limit = if expanded { usize::MAX } else { EXCERPT };
    let (body, cut) = text::excerpt(&message.text, limit);
    let color = Palette::of(ui).text;
    let body = herdr::look::lined(RichText::new(body).color(color));
    // Lines longer than this are hard to read.
    let width = ui.available_width().min(theme::TEXT);
    ui.scope(|ui| {
        ui.set_max_width(width);
        ui.add(Label::new(body).wrap().selectable(true));
    });
    if cut || expanded {
        let label = if expanded {
            "Show less"
        } else {
            "Show the whole message"
        };
        if ui.add(Button::new(label).small()).clicked() {
            *wish = Some(Wish::Expand(entry.id()));
        }
    }
}

/// The most a picture takes up in a conversation.
const PICTURE: Vec2 = Vec2::new(420.0, 260.0);

fn attachment(app: &App, ui: &mut Ui, file: &Attachment, wish: &mut Option<Wish>) {
    ui.push_id(file.hash, |ui| {
        kit::small_controls(ui, |ui| {
            kit::icon(ui, icons::PAPERCLIP, theme::ICON, Tone::Plain);
            let save = Button::new("Save").icon(icons::DOWNLOAD_SIMPLE).small();
            if ui.add(save.blocked(app.model.blocked())).clicked() {
                *wish = Some(Wish::Save(file.clone()));
            }
            let line = look::attachment(file);
            kit::text(ui, &line, theme::regular(theme::BODY), None).on_hover_text(line);
        });
        let space = Vec2::new(ui.available_width().min(PICTURE.x), PICTURE.y);
        app.loaded.file(ui, file, space);
    });
}

fn states(app: &App, ui: &mut Ui, entry: &Entry, wish: &mut Option<Wish>) {
    let many = entry.copies.len() > LISTED;
    let each = !many || app.talk.expanded.contains(&entry.id());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
        if each {
            for copy in &entry.copies {
                let Some(state) = copy.state else { continue };
                let (look, about) = app.model.delivery(state, &copy.to);
                let word = match entry.copies.len() {
                    1 => look.word.into_owned(),
                    _ => format!("{}: {}", app.model.words(&copy.to), look.word),
                };
                let tip = format!("{}. {about}", copy.to);
                kit::badge(ui, look.icon, &word, look.tone).on_hover_text(tip);
            }
        } else {
            for (look, about, count) in counts(app, entry) {
                let word = format!("{count} {}", look.word.to_lowercase());
                kit::badge(ui, look.icon, &word, look.tone).on_hover_text(about);
            }
        }
        if many {
            let label = if each {
                "Show totals"
            } else {
                "Show each agent"
            };
            if ui.add(Button::new(label).small()).clicked() {
                *wish = Some(Wish::Expand(entry.id()));
            }
        }
        ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
    });
}

/// The answer can be given where the message is read.
fn question(app: &App, ui: &mut Ui, entry: &Entry, wish: &mut Option<Wish>) {
    let Some(status) = &app.model.status else {
        return;
    };
    let is_copy = |id| entry.copies.iter().any(|copy| copy.id == id);
    let open = status.approvals.iter();
    let here = app.here();
    let open = open.filter(|item| is_copy(item.id) && !is_answering(app, &here, item));
    let open: Vec<_> = open.collect();
    let Some(first) = open.first() else {
        return;
    };
    waiting::context(ui, first);
    let ids: Vec<_> = open.iter().map(|item| item.id).collect();
    kit::controls(ui, |ui| {
        if let Some(allow) = buttons(ui, app.model.blocked()) {
            *wish = Some(Wish::Answer(ids, allow));
        }
        kit::faint(ui, "Not delivered until you answer");
    });
}

fn counts(app: &App, entry: &Entry) -> Vec<(Look, &'static str, usize)> {
    let mut counts: Vec<(Look, &'static str, usize)> = Vec::new();
    for copy in &entry.copies {
        let Some(state) = copy.state else { continue };
        let (look, about) = app.model.delivery(state, &copy.to);
        match counts
            .iter_mut()
            .find(|(known, ..)| known.word == look.word)
        {
            Some((.., count)) => *count += 1,
            None => counts.push((look, about, 1)),
        }
    }
    counts
}
