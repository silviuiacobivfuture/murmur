//! Chooses which Claudes of the Human's machines take part in the room, and who leads.

use std::collections::BTreeSet;

use eframe::egui::{Id, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{Area, ArrangeAsk, ControlAsk, Failure, FoundClaude, NEW_AGENT, Request};

use super::{Next, permit};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, icon_button, row},
    manage::Manage,
    text,
    theme::{self, Tone},
};

/// The Claude sessions of one machine.
struct Group {
    machine: Label,
    is_this: bool,
    /// `None` while Claude Code is asked.
    found: Option<Vec<FoundClaude>>,
    failure: Option<Failure>,
}

#[derive(Default)]
pub struct Members {
    /// Of this machine first. Empty until it is shown, since the PIN may come before.
    groups: Vec<Group>,
    /// By Claude session.
    taken: BTreeSet<String>,
    lead: Option<String>,
    /// Only the sessions of this machine.
    only: Option<Label>,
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
    pub fn on(machine: Label) -> Self {
        Self {
            only: Some(machine),
            ..Self::default()
        }
    }

    pub fn found(&mut self, machine: &Label, claudes: Vec<FoundClaude>, failure: Option<Failure>) {
        if let Some(group) = self.groups.iter_mut().find(|one| one.machine == *machine) {
            (group.found, group.failure) = (Some(claudes), failure);
        }
    }

    pub fn refused(&mut self, machine: &Label, failure: Failure) {
        self.found(machine, Vec::new(), Some(failure));
    }

    /// Asks each own machine that is there.
    fn look(&mut self, app: &mut App) {
        let status = app.model.status.clone();
        let all = status.iter().flat_map(|status| &status.machines);
        let own = all.filter(|machine| machine.online && !machine.is_foreign);
        let only = self.only.as_ref();
        let own = own.filter(|machine| only.is_none_or(|only| machine.name == *only));
        let mut groups: Vec<_> = own
            .map(|machine| Group {
                machine: machine.name.clone(),
                is_this: machine.is_this,
                found: None,
                failure: None,
            })
            .collect();
        groups.sort_by_key(|group| !group.is_this);
        self.groups = groups;
        for group in &self.groups {
            ask(app, group);
        }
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
    fn chosen(&self) -> Vec<(&Group, &FoundClaude)> {
        let all = self.groups.iter();
        let all = all.flat_map(|group| group.found.iter().flatten().map(move |one| (group, one)));
        let mut chosen: Vec<_> = all
            .filter(|(_, claude)| self.taken.contains(&claude.claude_session))
            .collect();
        chosen.sort_by_key(|(_, claude)| self.lead.as_ref() != Some(&claude.claude_session));
        chosen
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if self.groups.is_empty() {
            self.look(app);
        }
        if super::title(ui, "Add agents to the room") {
            return Next::Close;
        }
        let status = app.model.status.clone();
        let has_lead = status.as_ref().is_some_and(|status| status.lead.is_some());
        let only = self.only.as_ref().map(Label::as_str);
        kit::note(
            ui,
            format!(
                "A room needs a lead, which gives out the work, and at least one worker. These \
                 are the Claude sessions of {}.",
                only.unwrap_or("your machines")
            ),
        );
        let below = theme::control(ui) + 72.0;
        let opens = ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(80.0))
            .show(ui, |ui| self.list(ui, has_lead))
            .inner;
        kit::note(
            ui,
            "A session that is open already gets messages from its next prompt on. You can also \
             type /murmur in it.",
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
                // None may be open, and then this is the way on.
                let start = Button::new(NEW_AGENT).icon(icons::PLUS);
                if ui.add(start.blocked(app.model.blocked())).clicked() {
                    app.new_agent_on(self.only.clone(), None);
                    next = Next::Close;
                }
                if ui.add(Button::new("Not now")).clicked() {
                    next = Next::Close;
                }
            });
        });
        if let Some(machine) = opens {
            // It looks again once that is closed. What was taken stays.
            self.groups.clear();
            permit::open(app, &machine, Area::Control);
        }
        next
    }

    /// Returns the machine that needs a yes first.
    fn list(&mut self, ui: &mut Ui, has_lead: bool) -> Option<Label> {
        ui.spacing_mut().item_spacing.y = 4.0;
        let (mut toggled, mut led, mut opens) = (None, None, None);
        for group in &self.groups {
            ui.add_space(8.0);
            kit::controls(ui, |ui| {
                kit::text(ui, group.machine.as_str(), theme::medium(theme::BODY), None);
                if group.is_this {
                    kit::faint(ui, "This machine");
                }
            });
            match &group.failure {
                Some(failure) if needs_yes(&failure.code) => {
                    kit::note(
                        ui,
                        "It does not show its sessions to your other machines yet.",
                    );
                    let word = Button::new("Allow it").icon(icons::HAND_PALM);
                    let name = format!("Allow it on {}", group.machine);
                    if ui.add(word.named(&name)).clicked() {
                        opens = Some(group.machine.clone());
                    }
                    continue;
                }
                Some(failure) => super::failure_lines(ui, failure),
                None => {}
            }
            let Some(found) = &group.found else {
                kit::faint(ui, "Looking for Claude sessions");
                continue;
            };
            if found.is_empty() && group.failure.is_none() {
                kit::note(ui, "No Claude session is open there now.");
            }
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
                                    kit::lead_badge(ui, "Lead");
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
        }
        if led.is_some() {
            self.lead = led;
        } else if let Some(session) = toggled {
            self.toggle(&session);
        }
        opens
    }

    fn add(&self, app: &mut App) {
        for (group, claude) in self.chosen() {
            let title = Some(claude.title.clone()).filter(|title| !title.is_empty());
            let request = Request::EnableAgent {
                claude_session: claude.claude_session.clone(),
                name: None,
                title,
                folder: claude.folder.clone().into(),
                switch: claude.agent.is_some(),
            };
            let adding = (called(claude), there(group, request));
            app.managing.adding.push_back(adding);
        }
        app.add_next_claude();
    }
}

/// Another machine did not get the yes for this, or the PIN changed since.
fn needs_yes(code: &str) -> bool {
    matches!(code, "control.not_allowed" | "proof.paused")
}

/// A request for the machine of these sessions.
fn there(group: &Group, change: Request) -> Request {
    match group.is_this {
        true => change,
        false => Request::Control(ControlAsk::Do {
            machine: group.machine.clone(),
            room: None,
            change: Box::new(change),
            sure: false,
            password: None,
        }),
    }
}

fn ask(app: &mut App, group: &Group) {
    let request = there(group, Request::Arrange(ArrangeAsk::FindClaudes));
    app.act(Manage::Claudes(group.machine.clone()).into(), request);
}
