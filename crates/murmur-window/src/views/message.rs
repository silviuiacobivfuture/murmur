//! One message: who wrote it, its text and files, and how far it got.

use eframe::egui::{
    Align, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Rect, Role, Sense, Ui, UiBuilder,
    Vec2, WidgetInfo,
};
use murmur_core::{Address, Recipient};
use murmur_proto::{Attachment, EntryId, Message};

use super::{
    message_foot,
    painted::{self, Goes},
    waiting::{self, buttons, is_answering},
    ways::Way,
};
use crate::{
    app::App,
    format::Block,
    icons,
    kit::{self, Button},
    look, people, text,
    theme::{self, Actor, Palette, Tone},
    threads::{self, Entry},
    whose::Named,
};

/// Longer texts are cut until they are expanded.
const EXCERPT: usize = 2_500;
/// How wide one's own words are at least beside a title.
const LEAST: f32 = 300.0;

/// What the Human asked for on a message.
pub enum Wish {
    Way(EntryId, Way),
    Expand(EntryId),
    Save(Attachment),
    /// A picture, large.
    See(Attachment),
    /// To the message that this one answers.
    Jump(EntryId),
    Go(Goes),
    /// Whether these copies may be delivered.
    Answer(Vec<EntryId>, bool),
}

/// What somebody said. The Human's own words, which are in `mine`, lie at the right
/// on a tone, about as wide as they are. An empty text needs all of the room.
pub fn said(ui: &mut Ui, mine: Option<&str>, contents: impl FnOnce(&mut Ui)) -> Rect {
    match mine {
        Some(words) => bubble(ui, words, LEAST, contents),
        None => {
            let margin = Margin {
                top: 8,
                bottom: 12,
                ..Margin::ZERO
            };
            framed(ui, Frame::new().inner_margin(margin), contents)
        }
    }
}

fn bubble(ui: &mut Ui, words: &str, least: f32, contents: impl FnOnce(&mut Ui)) -> Rect {
    let p = Palette::of(ui);
    let margin = Margin::symmetric(14, 10);
    let all = ui.available_width();
    let widest = (all * 0.84).min(theme::TEXT + margin.sum().x);
    let width = match words {
        "" => widest,
        words => {
            let shown: String = words.chars().take(400).collect();
            let font = theme::regular(theme::BODY);
            let inside = widest - margin.sum().x;
            let words = ui.painter().layout(shown, font, p.text, inside);
            (words.size().x + margin.sum().x + 2.0).clamp(least.min(widest), widest)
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
    let is_mine = actor == Actor::Human;
    let margin = Margin::symmetric(0, 6);
    let rect = framed(ui, Frame::new().inner_margin(margin), |ui| {
        title(app, ui, with, entry, message);
        let mut contents = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if let Some(answered) = message.reply_to {
                quote(app, ui, answered, wish);
            }
            body(app, ui, entry, message, wish);
            for file in &message.attachments {
                attachment(app, ui, file, wish);
            }
        };
        match is_mine {
            true => {
                let words = width_of(ui, message);
                bubble(ui, words, 48.0, contents);
            }
            false => contents(ui),
        }
        message_foot::show(app, ui, entry, is_mine, is_marked(ui, entry.id()), wish);
        question(app, ui, entry, wish);
    });
    if !ui.is_visible() {
        return;
    }
    if app.talk.found == Some(entry.id()) {
        let tone = Palette::of(ui).accent.gamma_multiply(0.12);
        let over = Vec2::new(8.0, 0.0);
        // The list ends where the words do.
        let mut painter = ui.painter().clone();
        painter.set_clip_rect(ui.clip_rect().expand2(over));
        painter.rect_filled(rect.expand2(over), theme::ROUND, tone);
    }
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    kit::marks::note(ui, id, rect, false);
    kit::focus_ring(ui, &response, theme::ROUND);
}

/// The words that decide how wide a message is, or none if it needs all of the room.
fn width_of<'a>(ui: &Ui, message: &'a Message) -> &'a str {
    let blocks = painted::blocks(ui, text::start(&message.text, EXCERPT));
    let is_wide = |block: &Block| matches!(block, Block::Code { .. } | Block::Table(_));
    let needs_all =
        !message.attachments.is_empty() || message.reply_to.is_some() || blocks.iter().any(is_wide);
    if needs_all { "" } else { &message.text }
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
        || inside.is_some_and(|inside| last.rect.contains(inside.rect.center()))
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

/// Only where it is not plain already who wrote it, and to whom.
fn title(app: &App, ui: &mut Ui, with: &Recipient, entry: &Entry, message: &Message) {
    if let Some(subagent) = &entry.subagent {
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            let words = format!("To its subagent {}", text::one_line(&subagent.title(), 80));
            kit::badge(ui, icons::TREE_STRUCTURE, &words, Tone::Agent);
        });
        return;
    }
    let author = app.model.names.author(&entry.item, message);
    let human = people::author(&entry.item);
    let actor = actor(with, entry, author.as_ref());
    let to = app.model.names.receiver(message);
    let route = match (&author, &message.group, with) {
        // An answer to the Human is not addressed to the group.
        (Some(here), Some(_), _) if *here == to => None,
        (_, Some(group), Recipient::Agent(_)) => Some(format!("to @{group}")),
        (Some(_), None, Recipient::Agent(here)) if *here != to => {
            Some(format!("to {}", app.model.words(&to)))
        }
        (None, ..) if !app.model.is_this(&entry.item.machine) => {
            Some(format!("on {}", entry.item.machine))
        }
        _ => None,
    };
    if actor == Actor::Human {
        // Own words need no name, but those of a person with access do.
        let guest = entry.item.by_guest.is_some();
        let guest = guest.then(|| people::own_author(&entry.item));
        let words: Vec<_> = guest.into_iter().chain(route).collect();
        if !words.is_empty() {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                kit::faint(ui, words.join(", "));
            });
        }
        return;
    }
    let is_partner =
        matches!((&author, with), (Some(author), Recipient::Agent(here)) if author == here);
    // In its own conversation the title above says it already.
    if is_partner && route.is_none() && human.is_none() {
        return;
    }
    let named = match author.as_ref().filter(|_| !is_partner) {
        Some(author) => app.model.named(author),
        None => Named {
            title: match &author {
                Some(author) => app.model.title(author),
                None => human.clone().unwrap_or_else(|| "You".into()),
            },
            place: None,
        },
    };
    // Beside the name a small window has no room for it.
    let is_below = theme::is_small(ui);
    kit::small_controls(ui, |ui| {
        let color = Palette::of(ui).actor(actor);
        kit::icon_in(ui, look::actor(actor), theme::ICON, color);
        let shown = kit::agent_name(ui, &named, theme::bold(theme::BODY), "");
        if let Some(address) = &author {
            shown.on_hover_text(address.to_string());
            if let Some(human) = human {
                kit::guest_badge(ui, &format!("of {human}"));
            }
        }
        if let Some(route) = route.as_ref().filter(|_| !is_below) {
            kit::faint(ui, route);
        }
    });
    if let Some(route) = route.filter(|_| is_below) {
        ui.add_space(-4.0);
        kit::indented(ui, theme::ICON + 8.0, |ui| kit::faint(ui, route));
    }
}

/// Leads to the message that this one answers.
fn quote(app: &App, ui: &mut Ui, answered: EntryId, wish: &mut Option<Wish>) {
    let item = app.model.history.get(answered).map(threads::as_message);
    let said = item.as_ref().and_then(|item| {
        let message = threads::message(item)?;
        let who = match app.model.names.author(item, message) {
            Some(author) => app.model.title(&author),
            None => people::author(item).unwrap_or_else(|| people::own_author(item)),
        };
        let words = match text::plain_line(&message.text, 120) {
            words if words.is_empty() => {
                text::plural(message.attachments.len() as u64, "file", "files")
            }
            words => words,
        };
        Some(format!("{who}: {words}"))
    });
    let line = said.unwrap_or_else(|| "An earlier message".into());
    let soft = Palette::of(ui).soft;
    let shown = kit::small_controls(ui, |ui| {
        kit::icon(
            ui,
            icons::ARROW_BEND_UP_LEFT,
            theme::ICON_SMALL,
            Tone::Plain,
        );
        kit::text_in(ui, &line, theme::regular(theme::SMALL), soft)
    });
    let id = shown.id.with("quote");
    let press = ui.interact(shown.rect, id, Sense::click());
    press.widget_info(|| WidgetInfo::labeled(Role::Button, true, &line));
    kit::focus_ring(ui, &press, theme::RADIUS);
    let press = press.on_hover_cursor(CursorIcon::PointingHand);
    if press.on_hover_text("Go to this message").clicked() {
        *wish = Some(Wish::Jump(answered));
    }
}

fn body(app: &App, ui: &mut Ui, entry: &Entry, message: &Message, wish: &mut Option<Wish>) {
    if message.text.trim().is_empty() {
        return;
    }
    let expanded = app.talk.expanded.contains(&entry.id());
    let shown = match expanded {
        true => &message.text,
        false => text::start(&message.text, EXCERPT),
    };
    let cut = shown.len() < message.text.len();
    // Lines longer than this are hard to read.
    let width = ui.available_width().min(theme::TEXT);
    ui.scope(|ui| {
        ui.set_max_width(width);
        if let Some(goes) = painted::show(app, ui, shown, &app.talk.finding()) {
            *wish = Some(Wish::Go(goes));
        }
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
        let space = Vec2::new(ui.available_width().min(PICTURE.x), PICTURE.y);
        if let Some(picture) = app.loaded.file(ui, file, space) {
            let id = picture.id.with("see");
            let press = ui.interact(picture.rect, id, Sense::click());
            let name = format!("Open the picture {}", text::one_line(&file.name, 80));
            press.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            kit::focus_ring(ui, &press, theme::RADIUS);
            if press.on_hover_cursor(CursorIcon::ZoomIn).clicked() {
                *wish = Some(Wish::See(file.clone()));
            }
        }
        kit::small_controls(ui, |ui| {
            kit::icon(ui, icons::FILE, theme::ICON, Tone::Plain);
            kit::right(ui, |ui| {
                let name = format!("Save {}", text::one_line(&file.name, 80));
                let save = Button::new("Save")
                    .named(&name)
                    .icon(icons::DOWNLOAD_SIMPLE);
                let save = save.small().icon_only().tip(&name);
                if ui.add(save.blocked(app.model.blocked())).clicked() {
                    *wish = Some(Wish::Save(file.clone()));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let line = look::attachment(file);
                    kit::text(ui, &line, theme::regular(theme::BODY), None).on_hover_text(line);
                });
            });
        });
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
