//! What a machine did by itself after an update, and what waits for the Human there.

use eframe::egui::Ui;
use murmur_core::Address;
use murmur_proto::{Area, LocalAsk, MachineInfo, Moved, MovedStep, Request, StepButton, StepState};

use super::{afar::set_there, title};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, permit},
    text,
    theme::Tone,
    views::fleet,
};

/// `None` for a machine that was just installed and has nothing to say.
pub(super) fn of(machine: &MachineInfo) -> Option<&Moved> {
    let moved = machine.facts.as_ref()?.moved.as_ref()?;
    let is_update = moved.before.is_some() && !moved.steps.is_empty();
    (is_update || moved.open().count() > 0).then_some(moved)
}

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let Some(moved) = of(machine).cloned() else {
        return;
    };
    let version = text::one_line(&moved.version, 40);
    let from = moved.before.as_ref();
    let from = from.map(|before| format!(" from {}", text::one_line(before, 40)));
    let from = from.unwrap_or_default();
    title(ui, &format!("Updated{from} to {version}"));
    for step in &moved.steps {
        line(ui, step);
        match step.button() {
            Some(StepButton::Again) => again(app, ui, machine, step),
            Some(StepButton::StartAgents) => agents(app, ui, machine, step),
            None => {}
        }
    }
}

fn line(ui: &mut Ui, step: &MovedStep) {
    let (glyph, tone) = match step.state {
        StepState::Done => (icons::CHECK_CIRCLE, Tone::Good),
        StepState::Kept => (icons::CHECK_CIRCLE, Tone::Plain),
        StepState::Login | StepState::Waits => (icons::WARNING, Tone::Warn),
        StepState::Failed => (icons::WARNING_CIRCLE, Tone::Bad),
    };
    kit::badge(ui, glyph, step.step.title(), tone);
    let fix = Some(&step.fix).filter(|fix| !fix.is_empty());
    let parts = [
        Some(step.said.clone()),
        Some(step.why.clone()).filter(|why| !why.is_empty()),
        fix.map(|fix| format!("What to do: {fix}")),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    kit::note(ui, text::clean(&parts.join(". ")));
}

fn again(app: &mut App, ui: &mut Ui, machine: &MachineInfo, step: &MovedStep) {
    let named = format!("{}: {}", StepButton::Again.words(), step.step.title());
    let away = (!machine.online).then_some("This machine is offline");
    let button = Button::new(StepButton::Again.words()).named(&named);
    let button = button.icon(icons::ARROWS_CLOCKWISE);
    if !ui
        .add(button.blocked(away.or(app.model.blocked())))
        .clicked()
    {
        return;
    }
    match app.may_set(machine.id) {
        true => {
            let request = Request::Local(LocalAsk::Repair);
            set_there(app, machine, None, request, "Tried again");
        }
        false => permit::open(app, &machine.name, Area::Control),
    }
}

/// Each has a button of its own, since a restart interrupts what the agent does.
fn agents(app: &mut App, ui: &mut Ui, machine: &MachineInfo, step: &MovedStep) {
    kit::note(ui, format!("{}:", StepButton::StartAgents.words()));
    let blocked = app.model.blocked();
    ui.horizontal_wrapped(|ui| {
        for agent in &step.agents {
            let named = format!("Restart {agent}");
            let button = Button::new(&named).icon(icons::ARROWS_CLOCKWISE);
            if ui.add(button.blocked(blocked)).clicked() {
                let agent = Address {
                    agent: agent.clone(),
                    machine: machine.name.clone(),
                };
                app.overlay = Some(Overlay::Confirm(fleet::restart(&agent)));
            }
        }
    });
}
