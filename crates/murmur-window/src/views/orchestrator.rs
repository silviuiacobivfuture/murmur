//! What to do when the orchestrator is away.

use eframe::egui::{CornerRadius, Frame, Margin, Ui};
use murmur_core::Address;
use murmur_proto::{AgentStatus, Failure, Leading, Request, Status};

use super::{begin, cards, roles};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Button, Select},
    model, names, overlays, people,
    place::Spot,
    text,
    theme::{Palette, Tone},
};

const WAIT: &str = "murmur stops asking. As soon as it is back, it leads again. You can still \
                    choose something else later, under Settings.";
const LEADS: &str = "It leads the work of this session: it splits up tasks and gathers the \
                     results. Your other agents go on with what they have, but nobody leads them. \
                     What to do is up to you.";

/// What the choices are about.
struct Gone<'a> {
    agent: &'a Address,
    restartable: bool,
    waits: bool,
}

/// One that waits is under Settings.
pub fn card(app: &mut App, ui: &mut Ui, status: &Status) {
    match &status.roles.leading {
        Leading::None | Leading::Here => {}
        Leading::Starting { machine } => kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let title = format!("A new orchestrator is starting on {machine}");
            let accent = Palette::of(ui).accent;
            let about = "This takes up to 90 seconds";
            cards::title(ui, icons::HOURGLASS, accent, &title, about);
            kit::note(
                ui,
                "It first reads what the old one was working on, and then leads your agents. You \
                 need not do anything.",
            );
        }),
        Leading::Away {
            agent,
            since,
            restartable,
            failure,
        } => {
            let gone = Gone {
                agent,
                restartable: *restartable,
                waits: false,
            };
            let about = gone_for(agent, *since);
            missing(app, ui, status, &gone, &about, failure.as_ref());
        }
        Leading::Waiting { agent } => {
            let gone = Gone {
                agent,
                restartable: false,
                waits: true,
            };
            missing(app, ui, status, &gone, &agent.to_string(), None);
        }
    }
}

fn gone_for(agent: &Address, since: u64) -> String {
    match since {
        0 => agent.to_string(),
        since => format!("{agent} · for {}", text::span(since, text::now())),
    }
}

/// The card of a session that is not shown. Its machines and agents are not
/// known here, so choosing one leads there.
pub fn elsewhere(app: &mut App, ui: &mut Ui, session: &str, agent: &Address, since: u64) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let color = Palette::of(ui).warn;
        let about = gone_for(agent, since);
        cards::title(ui, icons::CROWN, color, "The orchestrator is away", &about);
        kit::note(ui, LEADS);
        let known = app.sessions().iter().find(|known| known.id == session);
        if let Some(owner) = known.and_then(people::owner) {
            let owner = format!("This session belongs to {owner}, who alone decides about it.");
            kit::note(ui, owner);
            return;
        }
        ui.spacing_mut().item_spacing.y = 10.0;
        let waits = app.is_pending_in(session, |action| matches!(action, Action::Wait));
        let sending = waits.then_some("Already on its way");
        let wait = Button::new("Wait for it").icon(icons::CLOCK);
        let wait = wait.blocked(app.model.blocked().or(sending));
        if cards::press(ui, wait, WAIT) && cards::is_steady(app) {
            app.act_in(session, Action::Wait, Request::WaitForOrchestrator);
        }
        let another = Button::new("Choose another").icon(icons::CROWN).primary();
        let name = app.session_called(session);
        let about =
            format!("Goes to {name}, where you can choose another agent or start a new one.");
        let another = another.blocked(app.cannot_go(session));
        if cards::press(ui, another, &about) && cards::is_steady(app) {
            let spot = Spot {
                session: session.to_owned(),
                view: View::Home,
                who: None,
            };
            app.go_to(ui.ctx(), spot);
        }
    });
}

fn missing(
    app: &mut App,
    ui: &mut Ui,
    status: &Status,
    gone: &Gone,
    about: &str,
    failure: Option<&Failure>,
) {
    ui.push_id("orchestrator", |ui| {
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let (title, tone) = match gone.waits {
                true => ("You are waiting for the orchestrator", Tone::Plain),
                false => ("The orchestrator is away", Tone::Warn),
            };
            let color = Palette::of(ui).tone(tone);
            cards::title(ui, icons::CROWN, color, title, about);
            kit::note(ui, LEADS);
            if let Some(failure) = failure {
                failed(ui, failure);
            }
            choices(app, ui, status, gone);
        });
    });
}

fn failed(ui: &mut Ui, failure: &Failure) {
    Frame::new()
        .fill(Palette::of(ui).wash(Tone::Bad))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            cards::strong(ui, "The last start did not work");
            overlays::failure_lines(ui, failure);
        });
}

fn choices(app: &mut App, ui: &mut Ui, status: &Status, gone: &Gone) {
    let is_deciding = |action: &Action| {
        let restarts = matches!(action, Action::Restart(_));
        let starts = matches!(action, Action::Start(_));
        restarts || starts || matches!(action, Action::Wait | Action::Orchestrator(_))
    };
    let deciding = app.is_pending(is_deciding).then_some("Already on its way");
    let blocked = app.model.blocked().or(deciding);
    if let Some(closed) = app.model.guest() {
        kit::note(ui, format!("{closed}."));
        return;
    }
    ui.spacing_mut().item_spacing.y = 10.0;
    if gone.restartable {
        let agent = gone.agent;
        let restart = Button::new("Start it again")
            .icon(icons::ARROWS_CLOCKWISE)
            .primary()
            .blocked(blocked);
        let about = format!(
            "The same one goes on where it stopped, on {}.",
            agent.machine
        );
        if cards::press(ui, restart, &about) {
            let agent = agent.clone();
            app.act(
                Action::Restart(agent.clone()),
                Request::RestartAgent { agent },
            );
        }
    }
    if !gone.waits {
        let wait = Button::new("Wait for it")
            .icon(icons::CLOCK)
            .blocked(blocked);
        if cards::press(ui, wait, WAIT) {
            app.act(Action::Wait, Request::WaitForOrchestrator);
        }
    }
    another(app, ui, status, gone.agent, blocked);
    ui.add_space(2.0);
    kit::divider(ui);
    ui.add_space(2.0);
    begin::show(app, ui, status, gone.agent, !gone.restartable, blocked);
}

/// Lets an agent that runs already lead.
fn another(app: &mut App, ui: &mut Ui, status: &Status, gone: &Address, blocked: Option<&str>) {
    let mut agents = Vec::new();
    let mut options = Vec::new();
    for machine in roles::own(status).filter(|machine| machine.online) {
        for agent in &machine.agents {
            let address = names::address(machine, agent);
            if agent.status != AgentStatus::Offline && address != *gone {
                options.push((model::title(agent), address.to_string()));
                agents.push(address);
            }
        }
    }
    if agents.is_empty() {
        let none = Button::new("Choose another")
            .icon(icons::CROWN)
            .blocked(Some("No other agent of yours is running"));
        cards::press(ui, none, "No other agent of yours is running now.");
        return;
    }
    let about = "One of your running agents leads from now on, besides its own work.";
    let chosen = cards::outcome(ui, about, |ui| {
        let menu = Select {
            id: "new leader",
            name: "Choose another agent as orchestrator",
            word: "Choose another",
            width: ui.available_width(),
            blocked,
        };
        menu.show(ui, &options, None)
    });
    if let Some(agent) = chosen.and_then(|index| agents.get(index)).cloned() {
        app.act(
            Action::Orchestrator(agent.clone()),
            Request::SetOrchestrator { agent },
        );
    }
}
