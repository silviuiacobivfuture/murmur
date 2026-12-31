//! Finds a view, agent or group by typing part of its name.

use std::path::PathBuf;

use eframe::egui::{Align, Color32, Id, Layout as Lay, ScrollArea, Ui};
use murmur_core::Recipient;
use murmur_proto::Request;

use super::{Next, arrows, focus_once};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Field, Row, row},
    look, people,
    prefs::Layout,
    text,
    theme::{self, Tone},
    views::joining::{self, Missing},
    whose::Named,
};

const LINE: f32 = 46.0;
/// The entry with which murmur finds who gets a message.
const ROUTER: (&str, &str) = (
    "Let murmur choose",
    "Finds the room and agent for your words",
);

enum Purpose {
    GoTo,
    Write,
    Files(Vec<PathBuf>),
    /// For the message without an address, which goes with it.
    HandOver,
}

pub struct Finder {
    purpose: Purpose,
    query: String,
    selected: usize,
    focused: bool,
}

#[derive(Clone)]
enum Found {
    View(View),
    Recipient(Recipient),
    /// murmur finds out who gets it.
    Router,
    /// The layout that is not open now.
    Layout(Layout),
    /// The shared clipboard, for files.
    Clipboard,
}

impl Finder {
    fn new(purpose: Purpose) -> Self {
        Self {
            purpose,
            query: String::new(),
            selected: 0,
            focused: false,
        }
    }

    pub fn go_to() -> Self {
        Self::new(Purpose::GoTo)
    }

    pub fn write() -> Self {
        Self::new(Purpose::Write)
    }

    pub fn for_files(files: Vec<PathBuf>) -> Self {
        Self::new(Purpose::Files(files))
    }

    pub fn hand_over() -> Self {
        Self::new(Purpose::HandOver)
    }

    pub fn is_part_of_message(&self) -> bool {
        matches!(self.purpose, Purpose::HandOver)
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, hint) = match &self.purpose {
            Purpose::GoTo => ("Go to".to_owned(), "View, agent or @group"),
            Purpose::Write => ("New message".to_owned(), "Agent, agent@machine or @group"),
            Purpose::HandOver => ("Who gets it?".to_owned(), "Agent, agent@machine or @group"),
            Purpose::Files(files) => {
                let count = text::plural(files.len() as u64, "file", "files");
                (format!("Send {count} to"), "Agent, agent@machine or @group")
            }
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let found = self.find(app);
        let moved = arrows(ui, &mut self.selected, found.len());
        let enter = ui.input(super::is_entered);
        let field = Field::new("finder", hint)
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut self.query);
        focus_once(&mut self.focused, &field);
        if field.changed() {
            self.selected = 0;
        }
        if let Some(missing) = self.missing(app, &found) {
            joining::explain(ui, &missing, &joining::command(&app.model));
        }
        if found.is_empty() {
            return Next::Stay;
        }
        let mut chosen = enter.then(|| found.get(self.selected).cloned()).flatten();
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::vertical()
            .max_height(ui.ctx().content_rect().height() * 0.56)
            .show(ui, |ui| {
                for (index, target) in found.iter().enumerate() {
                    let selected = index == self.selected;
                    let response = line(app, ui, target, index, selected);
                    if selected && moved {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        chosen = Some(target.clone());
                    }
                }
            });
        match chosen {
            Some(target) => {
                self.choose(app, target);
                Next::Close
            }
            None => Next::Stay,
        }
    }

    fn find(&self, app: &App) -> Vec<Found> {
        let query = self.query.trim().to_lowercase();
        let mut found = Vec::new();
        match self.purpose {
            Purpose::GoTo => {
                let views = View::ALL.into_iter().filter(|view| view.is_called(&query));
                found.extend(views.map(Found::View));
                let other = other_layout(app);
                let (name, about) = layout_words(other);
                let words = format!("{name} {about}").to_lowercase();
                if !query.is_empty() && words.contains(&query) {
                    found.push(Found::Layout(other));
                }
            }
            Purpose::Files(_) if "shared clipboard".contains(&query) => {
                found.push(Found::Clipboard);
            }
            _ => {}
        }
        let mut recipients = app.model.recipients();
        recipients.retain(|recipient| {
            recipient.to_string().contains(&query)
                || app
                    .model
                    .title_of(recipient)
                    .to_lowercase()
                    .contains(&query)
        });
        // An agent that is not listed can still be written to by address. A group
        // that does not exist would reach nobody.
        if let Ok(typed @ Recipient::Agent(_)) = query.parse::<Recipient>()
            && !recipients.contains(&typed)
            && !app.model.is_removed(&typed)
        {
            recipients.push(typed);
        }
        // What begins with the letters is the likely one.
        recipients.sort_by_cached_key(|recipient| {
            let title = app.model.title_of(recipient).to_lowercase();
            !recipient.to_string().starts_with(&query) && !title.starts_with(&query)
        });
        let is_free = recipients.is_empty() || query.is_empty();
        found.extend(recipients.into_iter().map(Found::Recipient));
        let is_meant = is_router(&query);
        match self.purpose {
            // Names that were typed come first, and views in "Go to".
            Purpose::Write | Purpose::Files(_) if is_free => found.insert(0, Found::Router),
            Purpose::Write | Purpose::Files(_) => found.push(Found::Router),
            Purpose::GoTo if is_meant || app.herdr.is_open => found.push(Found::Router),
            Purpose::GoTo | Purpose::HandOver => {}
        }
        found
    }

    /// Why there is no agent to choose, where one was looked for.
    fn missing(&self, app: &App, found: &[Found]) -> Option<Missing> {
        let recipients: Vec<_> = found
            .iter()
            .filter_map(|found| match found {
                Found::Recipient(to) => Some(to.clone()),
                _ => None,
            })
            .collect();
        let missing = joining::missing(&app.model, &self.query, &recipients)?;
        let mut others = found.iter().filter(|one| !matches!(one, Found::Router));
        let is_empty = others.next().is_none();
        let is_needed = match self.purpose {
            Purpose::GoTo => is_empty,
            _ => is_empty || missing != Missing::Name,
        };
        is_needed.then_some(missing)
    }

    fn choose(&mut self, app: &mut App, target: Found) {
        let files = match &mut self.purpose {
            Purpose::Files(files) => std::mem::take(files),
            _ => Vec::new(),
        };
        match target {
            Found::View(view) => {
                app.set_layout(Layout::Murmur);
                app.go(view);
            }
            Found::Layout(layout) => app.set_layout(layout),
            Found::Router => {
                // Whoever typed no name began with the message.
                let words = self.query.trim();
                let is_search = words.starts_with('@')
                    || is_router(&words.to_lowercase())
                    || self
                        .find(app)
                        .iter()
                        .any(|one| !matches!(one, Found::Router));
                app.write_unaddressed(files, if is_search { "" } else { words });
            }
            Found::Recipient(to) if self.is_part_of_message() => app.give_unaddressed(to),
            Found::Recipient(to) if files.is_empty() => match (&self.purpose, to) {
                (Purpose::GoTo, Recipient::Agent(agent)) => app.open_agent(agent),
                (_, to) => app.open(to),
            },
            Found::Recipient(to) => app.attach(to, files),
            Found::Clipboard => {
                let action = Action::ShareFiles(files.len() as u64);
                app.act(action, Request::CopyFiles { files });
            }
        }
    }
}

fn other_layout(app: &App) -> Layout {
    match app.prefs.layout {
        Layout::Murmur => Layout::Herdr,
        Layout::Herdr => Layout::Murmur,
    }
}

fn layout_words(layout: Layout) -> (&'static str, &'static str) {
    match layout {
        Layout::Murmur => ("Layout: murmur", "The usual window"),
        Layout::Herdr => ("Layout: herdr", "Several agents side by side"),
    }
}

fn line(
    app: &App,
    ui: &mut Ui,
    target: &Found,
    index: usize,
    selected: bool,
) -> eframe::egui::Response {
    let (glyph, tone, name, about) = match target {
        Found::View(view) => (
            view.icon(),
            Tone::Plain,
            view.name().to_owned(),
            "View".into(),
        ),
        Found::Layout(layout) => {
            let (name, about) = layout_words(*layout);
            (icons::STACK, Tone::Plain, name.to_owned(), about.to_owned())
        }
        Found::Router => (
            icons::TREE_STRUCTURE,
            Tone::Accent,
            ROUTER.0.to_owned(),
            ROUTER.1.to_owned(),
        ),
        Found::Clipboard => (
            icons::CLIPBOARD_TEXT,
            Tone::Plain,
            "Shared clipboard".to_owned(),
            "Every machine in the room can then save them".into(),
        ),
        Found::Recipient(to @ Recipient::Group(name)) => {
            let about = app.model.about_group(name);
            (icons::USERS_THREE, Tone::Plain, to.to_string(), about)
        }
        Found::Recipient(to @ Recipient::Agent(address)) => match app.model.agent(address) {
            Some((machine, agent)) => {
                let state = look::agent(agent.status, machine.online);
                let of = people::of(people::other(machine));
                let about = format!("{of} · {}", state.word);
                let about = about.trim_start_matches([' ', '·']).to_owned();
                (state.icon, state.tone, app.model.title(address), about)
            }
            None => (
                icons::ROBOT,
                Tone::Plain,
                to.to_string(),
                "Not in the list of agents".into(),
            ),
        },
    };
    let named = match target {
        Found::Recipient(Recipient::Agent(who)) if app.model.agent(who).is_some() => {
            app.model.named_fully(who)
        }
        _ => Named {
            title: name.clone(),
            place: None,
        },
    };
    let label = match target {
        Found::Recipient(Recipient::Agent(who)) => format!("{name}, {who}, {about}"),
        _ => format!("{name}, {about}"),
    };
    let line = Row {
        id: Id::unique(("found", index)),
        height: theme::pressable(ui, LINE - ui.spacing().item_spacing.y),
        selected,
        bleed: 0.0,
        name: &label,
    };
    row(ui, &line, |ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        let font = theme::medium(theme::BODY);
        // What is said about it stays in the line, and the title gives way.
        let after = ui.painter().layout_no_wrap(
            about.clone(),
            theme::regular(theme::SMALL),
            Color32::WHITE,
        );
        let after = after.size().x + ui.spacing().item_spacing.x;
        let width = match target {
            // Its name says more than what is said about it.
            Found::Router => ui.available_width(),
            _ => (ui.available_width() - after).max(0.0),
        };
        ui.scope(|ui| {
            ui.set_max_width(width);
            kit::agent_name(ui, &named, font, "");
        });
        if !selected || theme::is_small(ui) {
            kit::faint(ui, about);
            return;
        }
        kit::right(ui, |ui| {
            kit::keys(ui, "Enter");
            let across = Lay::left_to_right(Align::Center);
            ui.with_layout(across, |ui| kit::faint(ui, about));
        });
    })
}

/// Whether the entry of the router was looked for.
fn is_router(query: &str) -> bool {
    !query.is_empty() && ROUTER.0.to_lowercase().contains(query)
}
