//! Above a message: who wrote it, where it went, and the message that it answers.

use eframe::egui::{Align, CursorIcon, Layout, Role, Sense, Ui, WidgetInfo};
use murmur_core::{Address, Recipient};
use murmur_proto::{EntryId, Item, Message};

use super::message::Wish;
use crate::{
    app::App,
    icons, kit,
    looks::{Who, Whose},
    people, text,
    theme::{self, Palette, Tone},
    threads::{self, Entry},
    whose::Named,
};

/// Whether these are the Human's own words, or count as such.
pub fn is_own(who: &Who) -> bool {
    matches!(who.whose, Whose::Me | Whose::Shared)
}

/// What is said about where a message went, and to whom.
enum Route {
    To(Recipient),
    On(String),
}

impl Route {
    fn of(app: &App, with: &Recipient, entry: &Entry, message: &Message) -> Option<Self> {
        let author = app.model.names.author(&entry.item, message);
        let to = app.model.names.receiver(message);
        let machine = &entry.item.machine;
        match (&author, &message.group, with) {
            // An answer to the Human is not addressed to the group.
            (Some(here), Some(_), _) if *here == to => None,
            (_, Some(group), Recipient::Agent(_)) => {
                Some(Self::To(Recipient::Group(group.clone())))
            }
            (Some(_), None, Recipient::Agent(here)) if *here != to => {
                Some(Self::To(Recipient::Agent(to)))
            }
            (None, ..) if !app.model.is_this(machine) => Some(Self::On(machine.to_string())),
            _ => None,
        }
    }

    fn show(&self, app: &App, ui: &mut Ui) {
        match self {
            Self::To(to) => {
                let who = app.model.look_with(to);
                let name = app.model.words_of(to);
                // At the right end, the first one is the outermost.
                let is_turned = ui.layout().prefer_right_to_left();
                if is_turned {
                    kit::who_mark(ui, who.whose, &name);
                }
                kit::faint(ui, "to");
                if !is_turned {
                    kit::who_mark(ui, who.whose, &name);
                }
            }
            Self::On(machine) => drop(kit::faint(ui, format!("on {machine}"))),
        }
    }
}

/// Who wrote it, and to whom where that is not this chat. Only the Human's own words need
/// no name.
pub fn title(
    app: &App,
    ui: &mut Ui,
    with: &Recipient,
    entry: &Entry,
    (message, who): (&Message, &Who),
) {
    if let Some(subagent) = &entry.subagent {
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            let words = format!("To its subagent {}", text::one_line(&subagent.title(), 80));
            kit::badge(ui, icons::TREE_STRUCTURE, &words, Tone::Agent);
        });
        return;
    }
    let route = Route::of(app, with, entry, message);
    if who.whose == Whose::Me && route.is_none() {
        return;
    }
    let author = app.model.names.author(&entry.item, message);
    let is_partner =
        matches!((&author, with), (Some(author), Recipient::Agent(here)) if author == here);
    let named = match author.as_ref() {
        Some(author) if !is_partner => app.model.named(author),
        _ => Named {
            title: writer(app, &entry.item, author.as_ref()),
            place: None,
        },
    };
    let name = |ui: &mut Ui| {
        // The name of a person is not said twice.
        let whose = match author {
            Some(_) => who.clone(),
            None => who.whose.into(),
        };
        let shown = kit::who_name(ui, &whose, &named, theme::bold(theme::BODY), "");
        if let Some(address) = &author {
            shown.on_hover_text(address.to_string());
        }
    };
    if is_own(who) {
        kit::small_controls(ui, |ui| {
            kit::right(ui, |ui| {
                if let Some(route) = &route {
                    route.show(app, ui);
                }
                kit::who_mark(ui, who.whose, &named.title);
            });
        });
        return;
    }
    // Beside the name a small window has no room for it.
    let is_below = theme::is_small(ui);
    kit::small_controls(ui, |ui| {
        name(ui);
        if let Some(route) = route.as_ref().filter(|_| !is_below) {
            route.show(app, ui);
        }
    });
    if let Some(route) = route.filter(|_| is_below) {
        ui.add_space(-4.0);
        kit::indented(ui, theme::ICON + 8.0, |ui| {
            kit::line(ui, 20.0, |ui| route.show(app, ui));
        });
    }
}

/// The name of whoever wrote a message.
pub fn writer(app: &App, item: &Item, author: Option<&Address>) -> String {
    match author {
        Some(author) => app.model.title(author),
        None => people::author(item).unwrap_or_else(|| people::own_author(item)),
    }
}

/// Leads to the message that this one answers.
pub fn quote(app: &App, ui: &mut Ui, answered: EntryId, wish: &mut Option<Wish>) {
    let item = app.model.history.get(answered).map(threads::as_message);
    let said = item.as_ref().and_then(|item| {
        let message = threads::message(item)?;
        let author = app.model.names.author(item, message);
        let who = app.model.look_of_writer(item, author.as_ref());
        let words = match text::plain_line(&message.text, 120) {
            words if words.is_empty() => {
                text::plural(message.attachments.len() as u64, "file", "files")
            }
            words => words,
        };
        Some((who, writer(app, item, author.as_ref()), words))
    });
    let (name, words) = match &said {
        Some((_, name, words)) => (format!("{name}: {words}"), words.as_str()),
        None => ("An earlier message".into(), "An earlier message"),
    };
    let soft = Palette::of(ui).soft;
    let shown = kit::small_controls(ui, |ui| {
        let glyph = icons::ARROW_BEND_UP_LEFT;
        kit::icon(ui, glyph, theme::ICON_SMALL, Tone::Plain);
        if let Some((who, name, _)) = &said {
            kit::who_mark(ui, who.whose, &text::one_line(name, 40));
        }
        kit::text_in(ui, words, theme::regular(theme::SMALL), soft)
    });
    let id = shown.id.with("quote");
    let press = ui.interact(shown.rect, id, Sense::click());
    press.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    kit::focus_ring(ui, &press, theme::RADIUS);
    let press = press.on_hover_cursor(CursorIcon::PointingHand);
    if press.on_hover_text("Go to this message").clicked() {
        *wish = Some(Wish::Jump(answered));
    }
}
