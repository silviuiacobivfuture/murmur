//! The palette: finds a view, an agent or group, a room, a machine or something to
//! do (see `actions.rs`) by typing part of its name.

use std::path::PathBuf;

use eframe::egui::{Context, ScrollArea, Ui};
use murmur_core::Recipient;
use murmur_proto::{MIN_FIND, Request};

use super::{
    Next, arrows, focus_once,
    found::{Found, line},
};
use crate::{
    action::Action,
    actions,
    app::{App, View},
    icons,
    kit::Field,
    prefs::Layout,
    seek::Part,
    text,
    views::joining::{self, Missing},
};

/// The entry with which murmur finds who gets a message.
pub(super) const ROUTER: (&str, &str) = (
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
            Purpose::GoTo => ("Find anything".to_owned(), "Agent, room, machine or action"),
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
            if joining::explain(ui, &missing, &joining::command(&app.model)) {
                // It takes the place of this one.
                app.new_agent();
                return Next::Close;
            }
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
                self.choose(app, ui.ctx(), target);
                Next::Close
            }
            None => Next::Stay,
        }
    }

    fn find(&self, app: &App) -> Vec<Found> {
        let query = self.query.trim().to_lowercase();
        let has = |texts: &[&str]| {
            texts
                .iter()
                .any(|text| text.to_lowercase().contains(&query))
        };
        // What begins with the letters is the likely one, then what has a word that
        // does.
        let rank = |name: &str| {
            let name = name.to_lowercase();
            match name.starts_with(&query) {
                true => 0,
                false if name.contains(&format!(" {query}")) => 1,
                false => 2,
            }
        };
        let mut all: Vec<(u8, Found)> = Vec::new();
        let is_palette = matches!(self.purpose, Purpose::GoTo);
        if is_palette {
            let views = View::ALL.into_iter().filter(|view| view.is_called(&query));
            all.extend(views.map(|view| (rank(view.name()), Found::View(view))));
        }
        let mut recipients = app.model.recipients();
        recipients.retain(|to| has(&[&to.to_string(), &app.model.title_of(to)]));
        // An agent that is not listed can still be written to by address. A group
        // that does not exist would reach nobody.
        if let Ok(typed @ Recipient::Agent(_)) = query.parse::<Recipient>()
            && !recipients.contains(&typed)
            && !app.model.is_removed(&typed)
        {
            recipients.push(typed);
        }
        let has_nobody = recipients.is_empty();
        all.extend(recipients.into_iter().map(|to| {
            let title = app.model.title_of(&to);
            (
                rank(&to.to_string()).min(rank(&title)),
                Found::Recipient(to),
            )
        }));
        if is_palette {
            let rooms = app
                .rooms()
                .iter()
                .filter(|room| has(&[room.name.as_str(), "room"]));
            all.extend(rooms.map(|room| (rank(room.name.as_str()), Found::Room(room.clone()))));
            let machines = app.model.status.iter().flat_map(|status| &status.machines);
            let machines = machines.filter(|one| has(&[one.name.as_str(), "machine"]));
            all.extend(machines.map(|one| {
                let found = Found::Machine(one.name.clone());
                (rank(one.name.as_str()), found)
            }));
            let deeds = actions::now(app).filter(|deed| has(&[deed.name, deed.words]));
            all.extend(deeds.map(|deed| (rank(deed.name), Found::Deed(deed))));
            let other = other_layout(app);
            if !query.is_empty() && has(&[layout_words(other).0]) {
                all.push((1, Found::Layout(other)));
            }
        }
        if !query.is_empty() {
            all.sort_by_key(|(rank, _)| *rank);
        }
        let mut found: Vec<_> = all.into_iter().map(|(_, found)| found).collect();
        if matches!(self.purpose, Purpose::Files(_)) && has(&["shared clipboard"]) {
            found.insert(0, Found::Clipboard);
        }
        let place = match has_nobody || query.is_empty() {
            true => 0,
            false => found.len(),
        };
        match self.purpose {
            // Names that were typed come first.
            Purpose::Write | Purpose::Files(_) => found.insert(place, Found::Router),
            Purpose::GoTo if app.herdr.is_open || is_router(&query) => found.push(Found::Router),
            Purpose::GoTo | Purpose::HandOver => {}
        }
        // Last, since Enter takes the first: what was typed may be in a text, and not a name.
        if is_palette && query.chars().count() >= MIN_FIND {
            found.push(Found::Words(self.query.trim().to_owned()));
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

    /// What has a name like this, without what can be done.
    pub(crate) fn names(app: &App, query: &str, most: usize) -> Vec<Found> {
        let finder = Self {
            query: query.to_owned(),
            ..Self::go_to()
        };
        let found = finder.find(app).into_iter();
        let is_name = |one: &Found| {
            matches!(
                one,
                Found::View(_) | Found::Recipient(_) | Found::Room(_) | Found::Machine(_)
            )
        };
        found.filter(is_name).take(most).collect()
    }

    pub(crate) fn choose(&mut self, app: &mut App, ctx: &Context, target: Found) {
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
            Found::Room(room) => {
                app.set_layout(Layout::Murmur);
                app.open_room(ctx, &room.id);
            }
            Found::Machine(name) => {
                app.set_layout(Layout::Murmur);
                app.open_machine(&name);
            }
            Found::Deed(deed) => (deed.run)(app, ctx),
            Found::Words(words) => {
                app.set_layout(Layout::Murmur);
                app.open_seek(Some(words), Part::Find);
            }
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

pub(super) fn layout_words(layout: Layout) -> (&'static str, &'static str) {
    match layout {
        Layout::Murmur => ("Layout: murmur", "The usual window"),
        Layout::Herdr => ("Layout: herdr", "Several agents side by side"),
    }
}

/// Whether the entry of the router was looked for.
fn is_router(query: &str) -> bool {
    !query.is_empty() && ROUTER.0.to_lowercase().contains(query)
}
