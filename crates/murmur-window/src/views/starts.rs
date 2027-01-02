//! Agents that start on a machine, those that murmur started there, and what others
//! wish for.

use eframe::egui::{Id, Label as Words, RichText, Ui};
use murmur_core::{Address, Label};
use murmur_proto::{
    AgentInfo, AgentStatus, AskedFor, MachineInfo, StartAsk, StartInfo, StartStep, StartedAgent,
    Starts, WishAnswer,
};

use super::fields::setting;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, row},
    names,
    overlays::{Overlay, new_agent::NewAgent},
    people,
    starting::{self, Starting},
    text::{self, one_line},
    theme::{self, Tone},
};

fn all(machine: &MachineInfo) -> Option<&Starts> {
    machine.facts.as_ref()?.starts.as_ref()
}

/// One start, as its machine tells it now.
pub fn info<'a>(app: &'a App, machine: &Label, id: &str) -> Option<&'a StartInfo> {
    let machines = &app.model.status.as_ref()?.machines;
    let machine = machines.iter().find(|one| one.name == *machine)?;
    all(machine)?.now.iter().find(|one| one.id == id)
}

pub fn called(info: &StartInfo, machine: &Label) -> String {
    match (&info.name, info.lead) {
        (Some(name), _) => format!("{name}@{machine}"),
        (None, true) => "The new lead".into(),
        (None, false) => format!("An agent on {machine}"),
    }
}

/// Those that still have to come. One that joined is in the list itself.
pub fn open(machine: &MachineInfo) -> Vec<StartInfo> {
    let now = all(machine).into_iter().flat_map(|starts| &starts.now);
    now.filter(|one| one.step != StartStep::Joined)
        .cloned()
        .collect()
}

/// Who asks for an agent on machines of this Human, and on which.
pub fn wishes(machines: &[MachineInfo]) -> Vec<(String, Label)> {
    let mut wishes = Vec::new();
    for machine in machines {
        for info in open(machine) {
            if info.step == StartStep::Wished {
                let by = info.wish.map_or("Somebody".into(), |wish| wish.by);
                wishes.push((one_line(&by, 80), machine.name.clone()));
            }
        }
    }
    wishes
}

/// What this Human asked the owner of a machine for, and still wants to know about.
pub fn asked_for(machine: &MachineInfo) -> Vec<&AskedFor> {
    let all = all(machine).filter(|_| machine.is_foreign);
    let is_there = |one: &&AskedFor| {
        let mut agents = machine.agents.iter();
        one.name.is_some() && agents.any(|agent| Some(&agent.name) == one.name.as_ref())
    };
    let all = all.into_iter().flat_map(|starts| &starts.asked_for);
    all.filter(|one| one.answer != Some(WishAnswer::Yes) || !is_there(one))
        .collect()
}

/// What became of a wish: a picture, its colour, and words.
pub fn answer(asked: Option<WishAnswer>, owner: &str) -> (&'static str, Tone, String, String) {
    let (glyph, tone, title, help) = match asked {
        None => (
            icons::HOURGLASS,
            Tone::Plain,
            format!("You asked {owner} for an agent"),
            "It waits for their answer for 24 hours.",
        ),
        Some(WishAnswer::Yes) => (
            icons::CHECK_CIRCLE,
            Tone::Good,
            format!("{owner} said yes"),
            "The agent appears here when it is in the room.",
        ),
        Some(WishAnswer::No) => (
            icons::X_CIRCLE,
            Tone::Plain,
            format!("{owner} said no"),
            "No agent starts. You can ask again.",
        ),
    };
    (glyph, tone, title, help.into())
}

fn answered(ui: &mut Ui, machine: &MachineInfo, asked: &AskedFor) {
    let owner = one_line(people::other(machine).unwrap_or_default(), 64);
    let (glyph, tone, title, help) = answer(asked.answer, &owner);
    let name = asked.name.as_ref();
    let name = name.map_or(String::new(), |name| format!("Name: {name} · "));
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(title).font(theme::medium(theme::BODY));
            ui.add(Words::new(title).wrap());
            kit::faint(
                ui,
                format!("{name}{}", text::when(asked.since, text::now())),
            );
            kit::note(ui, help);
        });
    });
}

/// What goes on, before the agents of its machine.
pub fn rows(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    for info in open(machine) {
        match info.step {
            StartStep::Wished => wish(app, ui, machine, &info),
            _ => start(app, ui, machine, &info),
        }
        ui.add_space(8.0);
    }
    for asked in asked_for(machine) {
        answered(ui, machine, asked);
        ui.add_space(8.0);
    }
}

fn words(info: &StartInfo, machine: &Label) -> (&'static str, Tone, String) {
    if let Some(failure) = &info.failure {
        let why = format!("Did not start: {}", one_line(&failure.message, 120));
        return (icons::WARNING_CIRCLE, Tone::Bad, why);
    }
    if let Some(hint) = &info.hint {
        return (icons::HAND_PALM, Tone::Warn, one_line(&hint.message, 120));
    }
    let words = match info.step {
        StartStep::Wished | StartStep::Asked if info.window => format!("{machine} opens a window"),
        StartStep::Wished | StartStep::Asked => format!("{machine} starts Claude"),
        StartStep::Opened => "The window is open".into(),
        StartStep::Running => "Claude runs, and joins next".into(),
        StartStep::Joined => "It joined the room".into(),
    };
    (icons::HOURGLASS, Tone::Agent, words)
}

fn start(app: &mut App, ui: &mut Ui, machine: &MachineInfo, info: &StartInfo) {
    let (glyph, tone, words) = words(info, &machine.name);
    let who = called(info, &machine.name);
    let line = Row {
        id: Id::unique(("start", machine.id.0, &info.id)),
        height: 56.0,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{who}: {words}"),
    };
    let response = row(ui, &line, |ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        kit::right(ui, |ui| {
            kit::leads(ui);
            let down = eframe::egui::Layout::top_down(eframe::egui::Align::Min);
            ui.with_layout(down, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(9.0);
                kit::text(ui, &who, theme::medium(theme::BODY), None);
                kit::text(ui, &words, theme::regular(theme::SMALL), Some(tone));
            });
        });
    });
    if response.on_hover_text(words).clicked() {
        let sheet = NewAgent::begun(machine.name.clone(), info.id.clone(), None);
        app.overlay = Some(Overlay::NewAgent(Box::new(sheet)));
    }
}

/// Somebody else wants an agent on a machine of this Human.
fn wish(app: &mut App, ui: &mut Ui, machine: &MachineInfo, info: &StartInfo) {
    let (by, why) = match &info.wish {
        Some(wish) => (one_line(&wish.by, 80), text::clean(&wish.why)),
        None => ("Somebody".into(), String::new()),
    };
    let name = info.name.as_ref();
    let name = name.map_or(String::new(), |name| format!("Name: {name} · "));
    let about = format!("{name}{}", text::when(info.since, text::now()));
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        kit::icon(ui, icons::HAND_PALM, theme::ICON_LIST, Tone::Warn);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = format!("{by} asks for an agent on {}", machine.name);
            let title = RichText::new(title).font(theme::medium(theme::BODY));
            ui.add(Words::new(title).wrap());
            kit::faint(ui, about);
            if !why.is_empty() {
                let why = RichText::new(why).font(theme::regular(theme::BODY));
                ui.add(Words::new(why).wrap());
            }
            ui.add_space(4.0);
            kit::controls(ui, |ui| {
                let blocked = app.model.blocked();
                let yes = Button::new("Choose where").icon(icons::FOLDER);
                if ui.add(yes.blocked(blocked)).clicked() {
                    let sheet = NewAgent::answer(machine.name.clone(), info.clone());
                    app.overlay = Some(Overlay::NewAgent(Box::new(sheet)));
                }
                if ui.add(Button::new("Say no").blocked(blocked)).clicked() {
                    let ask = StartAsk::Answer {
                        machine: machine.name.clone(),
                        id: info.id.clone(),
                        agent: None,
                    };
                    app.ask_start(Starting::No(by), ask);
                }
            });
        });
    });
}

/// How the Claude of an agent runs, as far as this can change it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    /// It ended, and can be opened again.
    Ended,
    /// Somebody started it in a terminal.
    ByHand,
    InWindow,
    Hidden,
}

/// `None` if its machine cannot be asked, or is too old for it.
pub fn runs(machine: &MachineInfo, agent: &AgentInfo) -> Option<Runs> {
    let starts = all(machine).filter(|_| machine.online && !machine.is_foreign)?;
    if agent.status == AgentStatus::Offline {
        return Some(Runs::Ended);
    }
    let its = |one: &&StartedAgent| one.agent == agent.name;
    Some(match starts.agents.iter().find(its) {
        None => Runs::ByHand,
        Some(one) if one.window => Runs::InWindow,
        Some(_) => Runs::Hidden,
    })
}

/// What can be done about how an agent runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Again,
    /// The same without a window.
    Hidden,
    Show,
    Stop,
}

impl Does {
    /// For the menu: its icon, its name and what it means.
    pub fn all(runs: Option<Runs>) -> Vec<(Self, [&'static str; 3])> {
        let again = "In its folder, with its old conversation.";
        let again = (Self::Again, [icons::ARROWS_CLOCKWISE, "Start again", again]);
        let hidden = "Without a window. You can open it later.";
        let hidden = (
            Self::Hidden,
            [icons::ROBOT, "Start in the background", hidden],
        );
        let show = "It opens on its machine.";
        let show = (Self::Show, [icons::DESKTOP, "Show its window", show]);
        let stop = (Self::Stop, [icons::X, "Stop", "Its conversation stays."]);
        match runs {
            Some(Runs::Ended) => vec![again, hidden],
            Some(Runs::Hidden) => vec![show, stop],
            Some(Runs::InWindow) => vec![stop],
            Some(Runs::ByHand) | None => Vec::new(),
        }
    }

    pub fn carry_out(self, app: &mut App, who: Address) {
        match self {
            Self::Again => app.start_again(who, None),
            Self::Hidden => app.start_again(who, Some(false)),
            Self::Show => app.show_window(who),
            Self::Stop => app.overlay = Some(starting::stop(&who)),
        }
    }
}

/// How its Claude runs, and what helps. For the page of an agent.
pub fn part(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) {
    let Some(runs) = runs(machine, agent) else {
        return;
    };
    let about = match runs {
        Runs::Ended => "It ended. Its conversation is kept.".into(),
        Runs::ByHand => "You started it yourself, in a terminal.".into(),
        Runs::InWindow => format!("It has a window on {}.", machine.name),
        Runs::Hidden => "It runs in the background, without a window.".into(),
    };
    let blocked = app.model.blocked();
    let mut all = Does::all(Some(runs));
    if !theme::is_small(ui) {
        // They are put from the right there.
        all.reverse();
    }
    let pressed = setting(ui, "Claude", &about, |ui| {
        let mut pressed = None;
        for (does, [glyph, name, _]) in all {
            let button = match does {
                Does::Stop => Button::new(name).danger(),
                _ => Button::new(name).icon(glyph),
            };
            if ui.add(button.blocked(blocked)).clicked() {
                pressed = Some(does);
            }
        }
        pressed
    });
    if let Some(does) = pressed {
        does.carry_out(app, names::address(machine, agent));
    }
}
