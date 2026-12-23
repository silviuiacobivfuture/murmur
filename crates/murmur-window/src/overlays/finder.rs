//! Finds a view, agent or team by typing part of its name.

use std::path::PathBuf;

use eframe::egui::{Id, Key, ScrollArea, Ui};
use murmur_core::Recipient;
use murmur_proto::Request;

use super::{Next, arrows, focus_once};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Field, Row, row},
    look, text,
    theme::{self, Tone},
};

const LINE: f32 = 44.0;

enum Purpose {
    GoTo,
    Write,
    Files(Vec<PathBuf>),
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

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, hint) = match &self.purpose {
            Purpose::GoTo => ("Go to".to_owned(), "View, agent or @team"),
            Purpose::Write => ("New message".to_owned(), "Agent, agent@machine or @team"),
            Purpose::Files(files) => {
                let count = text::plural(files.len() as u64, "file", "files");
                (format!("Send {count} to"), "Agent, agent@machine or @team")
            }
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let found = self.find(app);
        let moved = arrows(ui, &mut self.selected, found.len());
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        let field = Field::new("finder", hint)
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut self.query);
        focus_once(&mut self.focused, &field);
        if field.changed() {
            self.selected = 0;
        }
        if found.is_empty() {
            kit::note(
                ui,
                "Nothing has this name. Run /murmur in a Claude Code session to add it as an agent.",
            );
            return Next::Stay;
        }
        let mut chosen = enter.then(|| found.get(self.selected).cloned()).flatten();
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::vertical()
            .max_height(6.5 * LINE)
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
            Purpose::GoTo => found.extend(
                View::ALL
                    .into_iter()
                    .filter(|view| view.name().to_lowercase().contains(&query))
                    .map(Found::View),
            ),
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
        // Somebody who is not listed can still be written to by address.
        if let Ok(typed) = query.parse::<Recipient>()
            && !recipients.contains(&typed)
        {
            recipients.push(typed);
        }
        found.extend(recipients.into_iter().map(Found::Recipient));
        found
    }

    fn choose(&mut self, app: &mut App, target: Found) {
        let files = match &mut self.purpose {
            Purpose::Files(files) => std::mem::take(files),
            _ => Vec::new(),
        };
        match target {
            Found::View(view) => app.view = view,
            Found::Recipient(to) if files.is_empty() => app.open(to),
            Found::Recipient(to) => app.attach(to, files),
            Found::Clipboard => {
                let action = Action::ShareFiles(files.len() as u64);
                app.act(action, Request::CopyFiles { files });
            }
        }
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
        Found::Clipboard => (
            icons::CLIPBOARD_TEXT,
            Tone::Plain,
            "Shared clipboard".to_owned(),
            "Every machine in the session can then save them".into(),
        ),
        Found::Recipient(to @ Recipient::Team(name)) => {
            let teams = app.model.status.iter().flat_map(|status| &status.teams);
            let team = teams.into_iter().find(|team| team.name == *name);
            let about = team.map_or_else(
                || "No team has this name yet".into(),
                |team| text::plural(team.members.len() as u64, "agent", "agents"),
            );
            (icons::USERS_THREE, Tone::Plain, to.to_string(), about)
        }
        Found::Recipient(to @ Recipient::Agent(address)) => match app.model.agent(address) {
            Some((machine, agent)) => {
                let state = look::agent(agent.status, machine.online);
                let about = format!("{to} · {}", state.word);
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
    let label = format!("{name}, {about}");
    let line = Row {
        id: Id::unique(("found", index)),
        height: LINE - ui.spacing().item_spacing.y,
        selected,
        bleed: 0.0,
        name: &label,
    };
    row(ui, &line, |ui| {
        kit::icon(ui, glyph, 17.0, tone);
        kit::text(ui, name, theme::medium(theme::BODY), None);
        kit::faint(ui, about);
    })
}
