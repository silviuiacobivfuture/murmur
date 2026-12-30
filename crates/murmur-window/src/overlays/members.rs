//! Chooses which Claudes of this machine take part in the room, and who leads.

use std::collections::BTreeSet;

use eframe::egui::{Id, ScrollArea, Ui};
use murmur_proto::{ArrangeAsk, Failure, FoundClaude, Request};

use super::Next;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, icon_button, row},
    manage::Manage,
    text,
    theme::{self, Tone},
};

#[derive(Default)]
pub struct Members {
    asked: bool,
    /// `None` while Claude Code is asked.
    found: Option<Vec<FoundClaude>>,
    failure: Option<Failure>,
    /// By Claude session.
    taken: BTreeSet<String>,
    lead: Option<String>,
}

fn called(claude: &FoundClaude) -> String {
    match (&claude.agent, claude.title.trim()) {
        (Some(agent), _) => agent.name.to_string(),
        (None, "") => "Claude session without a name".into(),
        (None, title) => text::one_line(title, 80),
    }
}

fn about(claude: &FoundClaude) -> String {
    let mut about = text::one_line(&claude.folder, 120);
    if let Some(agent) = &claude.agent {
        about += &format!(" · leaves {}", agent.room);
        if agent.leads {
            about += ", which is then without a lead";
        }
    }
    if !claude.is_open {
        about += " · not open now";
    }
    about
}

impl Members {
    pub fn found(&mut self, claudes: Vec<FoundClaude>, failure: Option<Failure>) {
        self.found = Some(claudes);
        self.failure = failure;
    }

    pub fn refused(&mut self, failure: Failure) {
        self.found(Vec::new(), Some(failure));
    }

    fn toggle(&mut self, session: &str) {
        if !self.taken.remove(session) {
            self.taken.insert(session.to_owned());
        }
        let is_gone = |lead: &mut String| !self.taken.contains(lead);
        self.lead.take_if(is_gone);
    }

    /// Those that were taken. The first agent of a room leads it, so that one comes
    /// first.
    fn chosen(&self) -> Vec<&FoundClaude> {
        let all = self.found.iter().flatten();
        let mut chosen: Vec<_> = all
            .filter(|claude| self.taken.contains(&claude.claude_session))
            .collect();
        chosen.sort_by_key(|claude| self.lead.as_ref() != Some(&claude.claude_session));
        chosen
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if !std::mem::replace(&mut self.asked, true) {
            let request = Request::Arrange(ArrangeAsk::FindClaudes);
            app.act(Manage::Claudes.into(), request);
        }
        if super::title(ui, "Add agents to the room") {
            return Next::Close;
        }
        let status = app.model.status.clone();
        let has_lead = status.as_ref().is_some_and(|status| status.lead.is_some());
        kit::note(
            ui,
            "A room needs a lead, which gives out the work, and at least one worker. These are \
             the Claude sessions of this machine.",
        );
        let below = theme::control(ui) + 72.0;
        ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(80.0))
            .show(ui, |ui| self.list(ui, has_lead));
        kit::note(
            ui,
            "A session that is open already gets messages from its next prompt on. On your other \
             machines, type /murmur in Claude Code.",
        );
        let count = self.taken.len();
        let missing = match count {
            0 => Some("Choose at least one"),
            1 => None,
            _ => (!has_lead && self.lead.is_none()).then_some("Choose which one leads"),
        };
        let blocked = app.model.blocked().or(missing);
        let label = match count {
            0 => "Add".into(),
            count => format!("Add {}", text::plural(count as u64, "agent", "agents")),
        };
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let button = Button::new(&label).primary().blocked(blocked);
                if ui.add(button).clicked() {
                    self.add(app);
                    next = Next::Close;
                }
                if ui.add(Button::new("Not now")).clicked() {
                    next = Next::Close;
                }
            });
        });
        next
    }

    fn list(&mut self, ui: &mut Ui, has_lead: bool) {
        ui.spacing_mut().item_spacing.y = 4.0;
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let Some(found) = &self.found else {
            kit::faint(ui, "Looking for Claude sessions");
            return;
        };
        if found.is_empty() && self.failure.is_none() {
            kit::note(ui, "No Claude session is open on this machine now.");
        }
        let (mut toggled, mut led) = (None, None);
        for claude in found {
            let session = &claude.claude_session;
            let is_taken = self.taken.contains(session);
            let leads = self.lead.as_ref() == Some(session);
            let name = called(claude);
            let line = Row {
                id: Id::unique(("claude", session)),
                height: 44.0,
                selected: is_taken,
                bleed: 0.0,
                name: &format!("{name}, {}", if is_taken { "taken" } else { "not taken" }),
            };
            let pressed = row(ui, &line, |ui| {
                let glyph = match is_taken {
                    true => icons::CHECK_SQUARE,
                    false => icons::SQUARE,
                };
                kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
                kit::right(ui, |ui| {
                    if is_taken && !has_lead {
                        match leads {
                            true => {
                                kit::badge(ui, icons::CROWN, "Lead", Tone::Good);
                            }
                            false => {
                                let label = format!("Let {name} lead");
                                if icon_button(ui, icons::CROWN, &label).clicked() {
                                    led = Some(session.clone());
                                }
                            }
                        }
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        kit::text(ui, &name, theme::medium(theme::BODY), None);
                        kit::faint(ui, about(claude));
                    });
                });
            });
            if pressed.clicked() {
                toggled = Some(session.clone());
            }
        }
        if led.is_some() {
            self.lead = led;
        } else if let Some(session) = toggled {
            self.toggle(&session);
        }
    }

    fn add(&self, app: &mut App) {
        for claude in self.chosen() {
            let title = Some(claude.title.clone()).filter(|title| !title.is_empty());
            let request = Request::EnableAgent {
                claude_session: claude.claude_session.clone(),
                name: None,
                title,
                folder: claude.folder.clone().into(),
                switch: claude.agent.is_some(),
            };
            app.act(Manage::AddClaude(called(claude)).into(), request);
        }
    }
}
