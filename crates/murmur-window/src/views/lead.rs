//! What to do when the lead is away.

use eframe::egui::Ui;
use murmur_core::Address;
use murmur_proto::{Failure, Leading, Request, StartLack, Status};

use super::{cards, joining, serving};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Button, Select},
    overlays::{self, dismiss, new_agent::Leads},
    people,
    place::Spot,
    text,
    theme::{Palette, Tone},
};

const WAIT: &str = "murmur stops asking. As soon as it is back, it leads again. You can still \
                    choose something else later, under Rooms.";
const LEADS: &str = "It leads the work of this room: it splits up tasks and gathers the \
     results. Your other agents go on with what they have, but nobody leads them. After 3 \
     minutes, murmur gives the lead to another one by itself. You can also decide now.";

const NOBODY: &str = "Nobody gives out work here now.";

/// What the choices are about.
struct Gone<'a> {
    agent: &'a Address,
    restartable: bool,
    waits: bool,
    /// By the Human, so nobody waits for it.
    removed: bool,
}

impl Gone<'_> {
    fn title(&self) -> &'static str {
        match (self.removed, self.waits) {
            (true, true) => "Nobody leads this room for now",
            (true, false) => "This room has no lead",
            (false, true) => "You are waiting for the lead",
            (false, false) => "The lead is away",
        }
    }
}

/// One that waits is under Settings.
pub fn card(app: &mut App, ui: &mut Ui, status: &Status) {
    match &status.roles.leading {
        Leading::None | Leading::Here => {}
        Leading::Starting { machine } => kit::block(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let title = format!("A new lead is starting on {machine}");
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
            missing: lacks,
            removed,
        } => {
            let gone = Gone {
                agent,
                restartable: *restartable,
                waits: false,
                removed: *removed,
            };
            let about = gone_for(agent, *since, *removed);
            let lacks = lacks.as_deref();
            missing(app, ui, status, &gone, &about, (lacks, failure.as_ref()));
        }
        Leading::Waiting { agent, removed } => {
            let gone = Gone {
                agent,
                restartable: false,
                waits: true,
                removed: *removed,
            };
            let about = gone_for(agent, 0, *removed);
            missing(app, ui, status, &gone, &about, (None, None));
        }
    }
}

fn gone_for(agent: &Address, since: u64, removed: bool) -> String {
    match since {
        0 if removed => format!("You removed {agent}"),
        since if removed => format!("You removed {agent} {} ago", text::span(since, text::now())),
        0 => agent.to_string(),
        since => format!("{agent} · for {}", text::span(since, text::now())),
    }
}

/// The card of a room that is not shown. Its machines and agents are not
/// known here, so choosing one leads there.
pub fn elsewhere(
    app: &mut App,
    ui: &mut Ui,
    room: &str,
    (agent, since, removed): (&Address, u64, bool),
) {
    kit::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let color = Palette::of(ui).warn;
        let about = gone_for(agent, since, removed);
        let (title, words) = match removed {
            true => ("This room has no lead", NOBODY),
            false => ("The lead is away", LEADS),
        };
        cards::title(ui, icons::CROWN, color, title, &about);
        kit::note(ui, words);
        let known = app.rooms().iter().find(|known| known.id == room);
        if let Some(owner) = known.and_then(people::owner) {
            let owner = format!("This room belongs to {owner}, who alone decides about it.");
            kit::note(ui, owner);
            return;
        }
        ui.spacing_mut().item_spacing.y = 10.0;
        let waits = app.is_pending_in(room, |action| matches!(action, Action::Wait));
        let sending = waits.then_some("Already on its way");
        let wait = Button::new("Wait for it").icon(icons::CLOCK);
        let wait = wait.blocked(app.model.blocked().or(sending));
        if !removed && cards::press(ui, wait, WAIT) && cards::is_steady(app) {
            app.act_in(room, Action::Wait, Request::WaitForLead);
        }
        let another = Button::new("Choose who leads").icon(icons::CROWN).primary();
        let name = app.room_called(room);
        let about =
            format!("Goes to {name}, where you can start a new lead or choose another agent.");
        let another = another.blocked(app.cannot_go(room));
        if cards::press(ui, another, &about) && cards::is_steady(app) {
            let spot = Spot {
                room: room.to_owned(),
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
    (lacks, failure): (Option<&str>, Option<&Failure>),
) {
    ui.push_id("lead", |ui| {
        kit::block(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let tone = match gone.waits {
                true => Tone::Plain,
                false => Tone::Warn,
            };
            let color = Palette::of(ui).tone(tone);
            cards::title(ui, icons::CROWN, color, gone.title(), about);
            kit::note(ui, if gone.removed { NOBODY } else { LEADS });
            if let Some(lacks) = lacks {
                cards::strong(ui, "murmur found nobody to lead");
                kit::note(ui, lacks);
            }
            if let Some(failure) = failure {
                failed(ui, failure);
            }
            choices(app, ui, status, gone);
        });
    });
}

fn failed(ui: &mut Ui, failure: &Failure) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        cards::strong(ui, "The last start did not work");
        overlays::failure_lines(ui, failure);
    });
}

fn choices(app: &mut App, ui: &mut Ui, status: &Status, gone: &Gone) {
    let is_deciding = |action: &Action| {
        let restarts = matches!(action, Action::Restart(_));
        restarts || matches!(action, Action::Wait | Action::Lead(_))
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
    start(app, ui, status, gone, blocked);
    another(app, ui, gone.agent, blocked);
    if gone.waits {
        return;
    }
    let (word, glyph, about) = match gone.removed {
        true => (
            "Nobody for now",
            icons::PROHIBIT,
            "murmur stops asking. You can choose somebody later, under Rooms.",
        ),
        false => ("Wait for it", icons::CLOCK, WAIT),
    };
    let wait = Button::new(word).icon(glyph).blocked(blocked);
    if cards::press(ui, wait, about) {
        app.act(Action::Wait, Request::WaitForLead);
    }
}

/// One button, and the sheet asks for the rest. Only if no machine can start one, each
/// says what it needs.
fn start(app: &mut App, ui: &mut Ui, status: &Status, gone: &Gone, blocked: Option<&str>) {
    let lacks: Vec<_> = serving::own(status)
        .map(|machine| (machine, StartLack::of(machine)))
        .collect();
    if lacks.iter().any(|(_, lack)| lack.is_none()) {
        let word = match gone.removed {
            true => "Start a new lead",
            false => "Start a new one",
        };
        let start = Button::new(word).icon(icons::ROBOT).blocked(blocked);
        let start = match gone.restartable {
            true => start,
            false => start.primary(),
        };
        let about =
            "You choose where. It gets a summary of what was going on, and leads from then on.";
        if cards::press(ui, start, about) {
            app.new_lead(Leads::default());
        }
        return;
    }
    cards::strong(ui, "No machine can start a new one now");
    for (machine, lack) in lacks {
        if let Some(lack) = lack {
            ui.push_id(("no start", machine.id), |ui| {
                joining::lack_line(app, ui, machine, lack);
            });
        }
    }
}

/// Lets an agent that runs already lead, if there is one.
fn another(app: &mut App, ui: &mut Ui, gone: &Address, blocked: Option<&str>) {
    let others = dismiss::others(app, gone);
    if others.is_empty() {
        return;
    }
    let options: Vec<_> = others
        .iter()
        .map(|(address, title)| (title.clone(), address.to_string()))
        .collect();
    let about = "One of your running agents leads from now on. Its tasks go back to To do.";
    let chosen = cards::outcome(ui, about, |ui| {
        let menu = Select {
            id: "new leader",
            name: "Choose another agent as lead",
            word: "Choose another agent",
            blocked,
        };
        menu.show(ui, &options, None)
    });
    if let Some((agent, _)) = chosen.and_then(|index| others.get(index)).cloned() {
        app.act(Action::Lead(agent.clone()), Request::SetLead { agent });
    }
}
