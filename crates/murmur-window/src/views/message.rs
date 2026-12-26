//! One message: who wrote it, its text and files, and how far it got.

use eframe::egui::{Align, CornerRadius, Frame, Label, Layout, Margin, RichText, Sense, Ui, Vec2};
use murmur_core::Recipient;
use murmur_proto::{Attachment, Delivery, EntryId, Message};

use super::waiting::{self, buttons, is_answering};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    look, people, text,
    theme::{self, Palette, Tone},
    threads::Entry,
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

pub fn draw(app: &App, ui: &mut Ui, with: &Recipient, entry: &Entry, wish: &mut Option<Wish>) {
    let Some(message) = entry.message() else {
        return;
    };
    let p = Palette::of(ui);
    let author = app.model.names.author(&entry.item, message);
    // The Human's own messages stand out by their background and their name.
    let is_own = author.is_none() && entry.item.other_human.is_none();
    let fill = if is_own { p.card } else { p.page };
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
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
    let (glyph, name) = match &author {
        Some(address) => (icons::ROBOT, app.model.title(address)),
        None => (icons::USER, human.clone().unwrap_or_else(|| "You".into())),
    };
    let is_agent = author.is_some();
    let to = app.model.names.receiver(message);
    let route = match (&author, &message.team, with) {
        // An answer to the Human is not addressed to the team.
        (Some(here), Some(_), _) if *here == to => None,
        (_, Some(team), Recipient::Agent(_)) => Some(format!("to @{team}")),
        (Some(_), None, Recipient::Agent(here)) if *here != to => {
            Some(format!("to {}", app.model.title(&to)))
        }
        (None, ..) => Some(format!("on {}", entry.item.machine)),
        _ => None,
    };
    kit::line(ui, 28.0, |ui| {
        kit::icon(ui, glyph, 15.0, Tone::Plain);
        kit::right(ui, |ui| {
            let time = entry.item.timestamp.millis;
            kit::faint(ui, text::when(time, text::now())).on_hover_text(text::exact(time));
            let reply = Button::new("Reply")
                .icon(icons::ARROW_BEND_UP_LEFT)
                .small()
                .bare();
            if ui.add(reply).clicked() {
                *wish = Some(Wish::Reply(entry.id(), text::one_line(&message.text, 80)));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let shown = kit::text(ui, name, theme::bold(theme::BODY), None);
                if let Some(address) = author {
                    shown.on_hover_text(address.to_string());
                }
                if let Some(human) = human.filter(|_| is_agent) {
                    kit::badge(ui, icons::USER, &human, Tone::Accent);
                }
                if let Some(route) = route {
                    kit::faint(ui, route);
                }
            });
        });
    });
}

fn quote(app: &App, ui: &mut Ui, answered: EntryId) {
    let line = match app.model.history.get(answered).map(|item| &item.event) {
        Some(murmur_proto::Event::Message(message)) => text::one_line(&message.text, 120),
        Some(murmur_proto::Event::Answer(answer)) => text::one_line(&answer.text, 120),
        _ => "an earlier message".into(),
    };
    ui.horizontal(|ui| {
        kit::icon(ui, icons::ARROW_BEND_UP_LEFT, 13.0, Tone::Plain);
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
    ui.add(
        Label::new(RichText::new(body).color(color))
            .wrap()
            .selectable(true),
    );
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
        kit::line(ui, 28.0, |ui| {
            kit::icon(ui, icons::PAPERCLIP, 15.0, Tone::Plain);
            let save = Button::new("Save").icon(icons::DOWNLOAD_SIMPLE).small();
            if ui.add(save.blocked(app.model.blocked())).clicked() {
                *wish = Some(Wish::Save(file.clone()));
            }
            let line = look::attachment(file);
            kit::text(ui, &line, theme::regular(theme::BODY), None).on_hover_text(line);
        });
        let room = Vec2::new(ui.available_width().min(PICTURE.x), PICTURE.y);
        app.loaded.file(ui, file, room);
    });
}

fn states(app: &App, ui: &mut Ui, entry: &Entry, wish: &mut Option<Wish>) {
    let many = entry.copies.len() > LISTED;
    let each = !many || app.talk.expanded.contains(&entry.id());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(5.0);
        if each {
            for copy in &entry.copies {
                let Some(state) = copy.state else { continue };
                let look = look::delivery(state);
                let word = match entry.copies.len() {
                    1 => look.word.to_owned(),
                    _ => format!("{}: {}", app.model.title(&copy.to), look.word),
                };
                let tip = format!("{}. {}", copy.to, look::explain_delivery(state));
                kit::badge(ui, look.icon, &word, look.tone).on_hover_text(tip);
            }
        } else {
            for (state, count) in counts(entry) {
                let look = look::delivery(state);
                let word = format!("{count} {}", look.word.to_lowercase());
                kit::badge(ui, look.icon, &word, look.tone)
                    .on_hover_text(look::explain_delivery(state));
            }
        }
        if many {
            let label = if each {
                "Show totals"
            } else {
                "Show each agent"
            };
            if ui.add(Button::new(label).small().bare()).clicked() {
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
    let open = open.filter(|item| is_copy(item.id) && !is_answering(app, item));
    let open: Vec<_> = open.collect();
    let Some(first) = open.first() else {
        return;
    };
    waiting::context(ui, first);
    let ids: Vec<_> = open.iter().map(|item| item.id).collect();
    kit::line(ui, theme::CONTROL, |ui| {
        if let Some(allow) = buttons(app, ui) {
            *wish = Some(Wish::Answer(ids, allow));
        }
        kit::faint(ui, "Not delivered until you answer");
    });
}

fn counts(entry: &Entry) -> Vec<(Delivery, usize)> {
    let mut counts: Vec<(Delivery, usize)> = Vec::new();
    for state in entry.copies.iter().filter_map(|copy| copy.state) {
        match counts.iter_mut().find(|(known, _)| *known == state) {
            Some((_, count)) => *count += 1,
            None => counts.push((state, 1)),
        }
    }
    counts
}
