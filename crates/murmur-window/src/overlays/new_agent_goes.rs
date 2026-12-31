//! How a start goes, step by step, with the reason and the way on when it stops.

use std::time::{Duration, Instant};

use eframe::egui::{ScrollArea, Ui};
use murmur_core::{Address, Label};
use murmur_proto::{StartInfo, StartStep};

use super::{
    Next,
    new_agent::NewAgent,
    new_agent_asks::{sentence, state},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Step, Went},
    text,
    theme::{self, Tone},
    views::starts,
};

/// News of another machine take a moment.
const PATIENCE: Duration = Duration::from_secs(15);

pub struct Begun {
    machine: Label,
    id: String,
    since: Instant,
    /// The agent that is started again. `None` for a new one.
    again: Option<Address>,
}

impl Begun {
    pub fn new(machine: Label, id: String, again: Option<Address>) -> Self {
        Self {
            machine,
            id,
            since: Instant::now(),
            again,
        }
    }
}

impl NewAgent {
    /// Shows a start that goes on.
    pub fn begun(machine: Label, id: String, again: Option<Address>) -> Self {
        let mut sheet = Self::on(machine.clone());
        sheet.begun = Some(Begun::new(machine, id, again));
        sheet
    }

    pub(super) fn going(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let Some(begun) = &self.begun else {
            return Next::Close;
        };
        let machine = begun.machine.clone();
        let info = starts::info(app, &machine, &begun.id).cloned();
        let is_over = |info: &StartInfo| info.failure.is_some() || info.step == StartStep::Joined;
        if !info.as_ref().is_some_and(is_over) {
            // The seconds go on while somebody looks.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let Some(info) = info else {
            let is_lost = begun.since.elapsed() > PATIENCE;
            return unknown(ui, &machine, is_lost);
        };
        let who = starts::called(&info, &machine);
        let is_in = info.step == StartStep::Joined;
        let title = if is_in {
            format!("{who} is in the room")
        } else if info.failure.is_some() {
            format!("{who} did not start")
        } else {
            format!("Starting {who}")
        };
        if super::whole_title(ui, &title) {
            return Next::Close;
        }
        let below = theme::control(ui) + 24.0;
        ScrollArea::vertical()
            .id_salt("start goes")
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                steps(ui, &info, &machine);
                if let Some(failure) = &info.failure {
                    super::failure_lines(ui, failure);
                } else if !is_in {
                    kit::note(
                        ui,
                        "You can close this. The start goes on, and Agents shows it.",
                    );
                }
            });
        self.goes_end(app, ui, &info)
    }

    fn goes_end(&mut self, app: &mut App, ui: &mut Ui, info: &StartInfo) -> Next {
        let again = self.begun.as_ref().and_then(|begun| begun.again.clone());
        let machine = self.machine.clone();
        // What was typed is still here, unless this only shows a start.
        let has_form = self.place.is_some();
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                if info.failure.is_some() && (has_form || again.is_some()) {
                    let retry = Button::new("Try again").primary();
                    if ui.add(retry.blocked(app.model.blocked())).clicked() {
                        match &again {
                            Some(agent) => {
                                next = Next::Close;
                                app.start_again(agent.clone());
                            }
                            None => {
                                self.begun = None;
                                self.start(app);
                            }
                        }
                    }
                    if has_form && ui.add(Button::new("Change it")).clicked() {
                        self.begun = None;
                    }
                }
                if let Some(name) = info
                    .name
                    .as_ref()
                    .filter(|_| info.step == StartStep::Joined)
                {
                    let word = format!("Open {name}");
                    if ui.add(Button::new(&word).primary()).clicked() {
                        app.open_agent(Address {
                            agent: name.clone(),
                            machine,
                        });
                        next = Next::Close;
                    }
                }
                if ui.add(Button::new("Close")).clicked() {
                    next = Next::Close;
                }
            });
        });
        next
    }
}

fn unknown(ui: &mut Ui, machine: &Label, is_lost: bool) -> Next {
    if super::title(ui, "Starting an agent") {
        return Next::Close;
    }
    let (title, help) = match is_lost {
        true => (
            format!("{machine} says nothing about it now"),
            "The start may still go on. The agent then appears in Agents.",
        ),
        false => (
            format!("Asked {machine}"),
            "It says in a moment how it goes.",
        ),
    };
    state(ui, icons::HOURGLASS, &title, help);
    let mut next = Next::Stay;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if ui.add(Button::new("Close")).clicked() {
                next = Next::Close;
            }
        });
    });
    next
}

fn steps(ui: &mut Ui, info: &StartInfo, machine: &Label) {
    let asked = format!("Asked {machine}");
    let mut titles = vec![(StartStep::Asked, asked.as_str())];
    if info.window {
        titles.push((StartStep::Opened, "Window open"));
    }
    titles.push((StartStep::Running, "Claude runs"));
    titles.push((StartStep::Joined, "In the room"));
    let next = titles.iter().position(|(step, _)| *step > info.step);
    let since = lasted(info.since);
    let list: Vec<_> = titles
        .iter()
        .enumerate()
        .map(|(index, (_, title))| {
            let (went, said) = match next {
                Some(next) if index > next => (Went::Later, None),
                Some(next) if index == next => match info.failure {
                    Some(_) => (Went::Failed, Some("It stopped here")),
                    None => (Went::Now, Some(since.as_str())),
                },
                _ => (Went::Done, None),
            };
            Step { title, went, said }
        })
        .collect();
    let hint = info.hint.as_ref().filter(|_| info.failure.is_none());
    kit::steps(ui, &list, |ui, index| {
        if let Some(hint) = hint.filter(|_| Some(index) == next) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                kit::icon(ui, icons::HAND_PALM, theme::ICON, Tone::Warn);
                let color = theme::Palette::of(ui).warn;
                let words = eframe::egui::RichText::new(sentence(&hint.message));
                let words = words.font(theme::regular(theme::BODY)).color(color);
                ui.add(eframe::egui::Label::new(words).wrap());
            });
            kit::note(ui, sentence(&hint.fix));
        }
    });
}

fn lasted(since: u64) -> String {
    let now = text::now();
    match now.saturating_sub(since) / 1000 {
        seconds @ 0..60 => format!("for {seconds} s"),
        _ => format!("for {}", text::span(since, now)),
    }
}
