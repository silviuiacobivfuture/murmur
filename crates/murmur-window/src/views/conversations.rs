//! Messages by agent and team, with the list of conversations beside them.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use eframe::egui::{self, Align, Id, Key, Layout, Modifiers, Panel, Ui};
use murmur_core::{Address, Recipient};
use murmur_proto::EntryId;

use super::{composer, joining, messages};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Field, Row, icon_button, row},
    look,
    names::Renames,
    people, text,
    theme::{self, Tone},
};

/// Below this width the list and the messages are shown one at a time.
pub const SPLIT: f32 = 620.0;

/// A list with more entries than this has a field to search in it.
const SHORT: usize = 12;

/// A message being written.
#[derive(Default, Clone)]
pub struct Draft {
    pub text: String,
    pub files: Vec<PathBuf>,
    /// The message it answers, and the start of its text.
    pub reply: Option<(EntryId, String)>,
    pub sending: bool,
    /// Whether the Human wants to approve each message this one leads to.
    pub ask_each: bool,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
    }
}

/// What the Human has open and written.
#[derive(Default)]
pub struct Talk {
    pub selected: Option<Recipient>,
    pub filter: String,
    pub drafts: HashMap<Recipient, Draft>,
    pub expanded: HashSet<EntryId>,
    pub layout: messages::Heights,
    /// Whether it was opened from another view, where going back leads.
    pub direct: bool,
    /// The agent whose work is open.
    pub worker: Option<Address>,
    /// The composer takes the focus in the next frame.
    pub focus: bool,
}

impl Talk {
    pub fn open(&mut self, with: Recipient) {
        if self.selected.as_ref() != Some(&with) {
            self.layout = messages::Heights::default();
            self.expanded.clear();
        }
        self.selected = Some(with);
        self.focus = true;
    }

    pub fn attach(&mut self, to: &Recipient, files: Vec<PathBuf>) {
        let draft = self.drafts.entry(to.clone()).or_default();
        for file in files {
            if !draft.files.contains(&file) {
                draft.files.push(file);
            }
        }
    }

    /// A message was sent, or failed and stays to be sent again.
    pub fn sent(&mut self, to: &Recipient, ok: bool) {
        if ok {
            self.drafts.remove(to);
        } else if let Some(draft) = self.drafts.get_mut(to) {
            draft.sending = false;
        }
    }

    /// A message is on its way again.
    pub fn sending(&mut self, to: &Recipient) {
        if let Some(draft) = self.drafts.get_mut(to) {
            draft.sending = true;
        }
    }

    pub fn unsent(&self) -> usize {
        let drafts = self.drafts.values();
        drafts
            .filter(|draft| !draft.sending && !draft.is_empty())
            .count()
    }

    pub fn renamed(&mut self, renames: &Renames) {
        if let Some(selected) = &mut self.selected {
            *selected = renames.recipient(selected);
        }
        if let Some(worker) = &mut self.worker {
            *worker = renames.address(worker);
        }
        for (with, old) in std::mem::take(&mut self.drafts) {
            let draft = self.drafts.entry(renames.recipient(&with)).or_default();
            if draft.is_empty() {
                *draft = old;
            } else {
                draft.text = format!("{}\n{}", draft.text, old.text);
                draft.files.extend(old.files);
            }
        }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let split = app.is_split();
    if split && app.talk.selected.is_none() {
        // The most recent conversation is the likely one.
        app.talk.selected = app.model.sorted.threads.first().map(|t| t.with.clone());
    }
    step(app, ui);
    if split {
        let width = (ui.available_width() * 0.32).clamp(220.0, 320.0);
        Panel::left("conversations")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(width)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                right: 14,
                ..egui::Margin::ZERO
            }))
            .show(ui, |ui| list(app, ui, true));
    }
    match app.talk.selected.clone() {
        Some(with) => conversation(app, ui, &with, !split),
        None if split => nothing(app, ui),
        None => list(app, ui, false),
    }
}

fn nothing(app: &App, ui: &mut Ui) {
    let help = if app.model.agents().next().is_none() {
        "You can write the first one as soon as an agent has joined."
    } else {
        "Choose an agent or team to write the first one. Messages between agents appear here too."
    };
    kit::empty(ui, icons::CHAT_TEXT, "No messages yet", help);
}

/// Alt with the arrow keys moves through the conversations.
fn step(app: &mut App, ui: &Ui) {
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::ALT, key));
    let by = i64::from(pressed(Key::ArrowDown)) - i64::from(pressed(Key::ArrowUp));
    if by == 0 || app.overlay.is_some() {
        return;
    }
    let all = listed(app);
    let now = all
        .iter()
        .position(|with| Some(with) == app.talk.selected.as_ref());
    let next = now.map_or(0, |now| now as i64 + by);
    if let Some(with) = usize::try_from(next).ok().and_then(|next| all.get(next)) {
        app.open(with.clone());
    }
}

/// Conversations with messages first, then everybody else.
fn listed(app: &App) -> Vec<Recipient> {
    let mut all: Vec<_> = app
        .model
        .sorted
        .threads
        .iter()
        .map(|t| t.with.clone())
        .collect();
    let known: HashSet<_> = all.iter().cloned().collect();
    let others = app.model.recipients().into_iter();
    all.extend(others.filter(|with| !known.contains(with)));
    let filter = app.talk.filter.trim().to_lowercase();
    if !filter.is_empty() {
        all.retain(|with| {
            with.to_string().contains(&filter)
                || app.model.title_of(with).to_lowercase().contains(&filter)
        });
    }
    all
}

fn list(app: &mut App, ui: &mut Ui, split: bool) {
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            // Beside the messages there is no room for the word.
            super::overview::new_message(app, ui, split);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Messages", theme::bold(theme::TITLE), None);
            });
        });
    });
    super::parts(app, ui);
    let all = listed(app);
    // A small window needs the room for the list, as long as that is short.
    if !theme::is_small(ui) || !app.talk.filter.is_empty() || all.len() > SHORT {
        let field = Field::new("conversation filter", "Find by name")
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut app.talk.filter);
        if app.overlay.is_none() && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            field.request_focus();
        }
    }
    if let Some(missing) = joining::missing(&app.model, &app.talk.filter, &all) {
        joining::explain(ui, &missing, &joining::command(&app.model));
    }
    if all.is_empty() {
        return;
    }
    let mut opened = None;
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        58.0 - ui.spacing().item_spacing.y,
        all.len(),
        |ui, range| {
            for with in &all[range] {
                if item(app, ui, with) {
                    opened = Some(with.clone());
                }
            }
        },
    );
    if let Some(with) = opened {
        app.open(with);
    }
}

fn item(app: &App, ui: &mut Ui, with: &Recipient) -> bool {
    let title = app.model.title_of(with);
    let last = app.model.sorted.thread(with).and_then(|t| t.entries.last());
    let draft = app.talk.drafts.get(with).filter(|draft| !draft.is_empty());
    let preview = match (draft, last) {
        (Some(draft), _) => format!("Draft: {}", text::one_line(&draft.text, 80)),
        (None, Some(entry)) => entry.message().map_or_else(String::new, |message| {
            let who = match app.model.names.author(&entry.item, message) {
                None => format!(
                    "{}: ",
                    people::author(&entry.item).unwrap_or_else(|| "You".into())
                ),
                Some(author) if matches!(with, Recipient::Agent(here) if *here == author) => {
                    String::new()
                }
                Some(author) => format!("{}: ", app.model.title(&author)),
            };
            let body = match text::one_line(&message.text, 80) {
                body if body.is_empty() => {
                    text::plural(message.attachments.len() as u64, "file", "files")
                }
                body => body,
            };
            format!("{who}{body}")
        }),
        (None, None) => "No messages yet".into(),
    };
    let name = format!("{title}, {with}");
    let line = Row {
        id: Id::unique(("conversation", with)),
        height: 58.0 - ui.spacing().item_spacing.y,
        selected: app.talk.selected.as_ref() == Some(with),
        bleed: 0.0,
        name: &name,
    };
    row(ui, &line, |ui| {
        let (glyph, tone) = glyph(app, with);
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                kit::right(ui, |ui| {
                    if let Some(entry) = last {
                        let time = entry.item.timestamp.millis;
                        kit::faint(ui, text::when(time, text::now()));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        kit::text(ui, &title, theme::medium(theme::BODY), None);
                    });
                });
            });
            kit::faint(ui, preview);
        });
    })
    .on_hover_text(name.as_str())
    .clicked()
}

pub fn glyph(app: &App, with: &Recipient) -> (&'static str, Tone) {
    match with {
        Recipient::Team(_) => (icons::USERS_THREE, Tone::Plain),
        Recipient::Agent(address) => match app.model.agent(address) {
            Some((machine, agent)) => {
                let look = look::agent(agent.status, machine.online);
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
            about(app, ui, with);
            if let Recipient::Agent(agent) = with
                && app.model.agent(agent).is_some()
            {
                let name = format!("See the work of {}", app.model.title(agent));
                let work = Button::new("What it did").named(&name).icon(icons::WRENCH);
                let work = work.bare().icon_only().tip("What it did");
                if ui.add(work).clicked() {
                    app.open_agent(agent.clone());
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = app.model.title_of(with);
                let address = with.to_string();
                kit::text(ui, &title, theme::bold(theme::TITLE), None).on_hover_text(&title);
                // Where the list is hidden, it is in the line below.
                if title != address && !alone {
                    kit::text(ui, address, theme::regular(theme::SMALL), Some(Tone::Plain));
                }
            });
        });
    });
    whereabouts(app, ui, with, alone);
    Panel::bottom("composer")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().inner_margin(egui::Margin {
            top: 8,
            right: 6,
            ..egui::Margin::ZERO
        }))
        .show(ui, |ui| composer::show(app, ui, with));
    messages::show(app, ui, with);
}

/// What a tooltip in the overview says, for those who have no mouse.
fn whereabouts(app: &App, ui: &mut Ui, with: &Recipient, alone: bool) {
    let Recipient::Agent(address) = with else {
        return;
    };
    let mut about = Vec::new();
    if alone && app.model.title_of(with) != with.to_string() {
        about.push(with.to_string());
    }
    if let Some((machine, agent)) = app.model.agent(address) {
        about.extend(super::overview::place_of(app, address, agent));
        let running = super::fleet::subagents(machine, agent);
        about.extend(running.map(|running| format!("Subagents: {running}")));
    }
    if !about.is_empty() {
        kit::details(ui, about.join(" · "));
    }
}

/// Who is on the other side right now.
fn about(app: &mut App, ui: &mut Ui, with: &Recipient) {
    match with {
        Recipient::Agent(address) => {
            if let Some((machine, agent)) = app.model.agent(address) {
                let look = look::agent(agent.status, machine.online);
                kit::badge(ui, look.icon, look.word, look.tone);
                people::badge(ui, machine);
            } else {
                kit::badge(ui, icons::WARNING, "Not enabled now", Tone::Warn);
            }
        }
        Recipient::Team(name) => {
            let teams = app.model.status.iter().flat_map(|s| &s.teams);
            let members = teams.filter(|t| t.name == *name).map(|t| t.members.len());
            let label = text::plural(members.sum::<usize>() as u64, "agent", "agents");
            if ui
                .add(Button::new(&label).icon(icons::USERS_THREE))
                .clicked()
            {
                app.go(View::Teams);
            }
        }
    }
}
