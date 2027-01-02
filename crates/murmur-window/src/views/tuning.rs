//! The model and the effort as two lists, wherever they are chosen: for an agent, its
//! subagents, new agents, and the router.

use eframe::egui::Ui;
use murmur_proto::{Effort, MODELS, ROUTER_NOTE, Request, RouteAsk, Tune, TuneOf};

use super::fields::setting;
use crate::{
    action::Action,
    app::App,
    driving::{Doing, Seat},
    icons,
    kit::{self, Button, Checked, Select},
    overlays::{self, Overlay, pin::PinPrompt, tune::TuneSheet},
    router::Routing,
    text::{one_line, plural},
};

/// What is chosen, while a model without a short name can still be typed.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Edit {
    pub tune: Tune,
    pub is_other: bool,
}

impl Edit {
    pub fn of(tune: &Tune) -> Self {
        Self {
            tune: tune.clone(),
            is_other: false,
        }
    }

    pub fn why_not(&self) -> Option<&'static str> {
        let is_open = self.is_other && self.tune.model.is_none();
        is_open.then_some("Type the name of the model first")
    }
}

/// Where the lists stand, and what counts if nothing is chosen in them.
pub struct Lists<'a> {
    pub id: &'a str,
    pub usual: &'a str,
    pub blocked: Option<&'a str>,
}

const USUAL: &str = "The usual one";

fn effort_name(effort: Effort) -> &'static str {
    match effort {
        Effort::Low => "Low",
        Effort::Medium => "Medium",
        Effort::High => "High",
        Effort::Xhigh => "Extra high",
        Effort::Max => "Max",
    }
}

/// Returns whether something was chosen that can be used at once. What is typed is not
/// finished yet.
pub fn lists(ui: &mut Ui, lists: &Lists<'_>, edit: &mut Edit) -> bool {
    let before = edit.clone();
    let model = edit.tune.model.as_deref();
    let listed = MODELS.iter().position(|(id, _)| Some(*id) == model);
    let other = MODELS.len() + 1;
    let now = match listed {
        _ if edit.is_other => other,
        Some(at) => at + 1,
        None if model.is_some() => other,
        None => 0,
    };
    edit.is_other = now == other;
    let first = (USUAL.to_owned(), lists.usual.to_owned());
    let names = MODELS.map(|(_, name)| (name.to_owned(), String::new()));
    let last = (
        "Another one".to_owned(),
        "You type its full name.".to_owned(),
    );
    let options: Vec<_> = std::iter::once(first.clone())
        .chain(names)
        .chain([last])
        .collect();
    let word = options[now].0.as_str();
    let (id, name) = (format!("{} model", lists.id), format!("Model: {word}"));
    let about = "The short names mean the newest one.";
    let chosen = setting(ui, "Model", about, |ui| {
        let select = Select {
            id: &id,
            name: &name,
            word,
            blocked: lists.blocked,
        };
        select.show(ui, &options, Some(now))
    });
    if let Some(chosen) = chosen.filter(|chosen| *chosen != now) {
        edit.is_other = chosen == other;
        let model = chosen.checked_sub(1).and_then(|at| MODELS.get(at));
        edit.tune.model = model.map(|(id, _)| (*id).to_owned());
    }
    if edit.is_other {
        let mut typed = edit.tune.model.take().unwrap_or_default();
        Checked::new(
            &format!("{} model name", lists.id),
            "Full name of the model",
        )
        .help(Some("As /model in Claude Code takes it."))
        .show(ui, &mut typed);
        let typed = one_line(typed.trim(), 100);
        edit.tune.model = (!typed.is_empty()).then_some(typed);
    }
    let efforts = Effort::ALL.map(|effort| {
        let about = match effort {
            Effort::Low => "The quickest.",
            Effort::Max => "Thinks longest and costs most.",
            _ => "",
        };
        (effort_name(effort).to_owned(), about.to_owned())
    });
    let options: Vec<_> = std::iter::once(first).chain(efforts).collect();
    let now = Effort::ALL
        .iter()
        .position(|effort| Some(*effort) == edit.tune.effort)
        .map_or(0, |at| at + 1);
    let word = options[now].0.as_str();
    let (id, name) = (format!("{} effort", lists.id), format!("Effort: {word}"));
    let about = "How hard it thinks. Some models have none.";
    let chosen = setting(ui, "Effort", about, |ui| {
        let select = Select {
            id: &id,
            name: &name,
            word,
            blocked: lists.blocked,
        };
        select.show(ui, &options, Some(now))
    });
    if let Some(chosen) = chosen {
        let effort = chosen.checked_sub(1).and_then(|at| Effort::ALL.get(at));
        edit.tune.effort = effort.copied();
    }
    !edit.is_other && *edit != before
}

/// Lists that count at once, with a button only for a name that was typed. Returns what
/// is to be saved.
fn at_once(app: &mut App, ui: &mut Ui, asks: &Lists<'_>, now: &Tune) -> Option<Tune> {
    let kept = app.driving.edits.remove(asks.id);
    let mut edit = kept.unwrap_or_else(|| Edit::of(now));
    let mut is_done = lists(ui, asks, &mut edit);
    if !edit.is_other {
        return is_done.then_some(edit.tune);
    }
    if edit.tune != *now {
        let save = Button::new("Save").primary().small();
        let why = edit.why_not().or(asks.blocked);
        is_done = ui.add(save.blocked(why)).clicked();
    }
    if is_done {
        return Some(edit.tune);
    }
    app.driving.edits.insert(asks.id.to_owned(), edit);
    None
}

/// The model of the router of one machine. Returns what to ask that machine for.
pub fn router(app: &mut App, ui: &mut Ui, id: &str, now: &Tune) -> Option<RouteAsk> {
    let asks = Lists {
        id,
        usual: "Sonnet, which is enough for most.",
        blocked: app.model.blocked(),
    };
    let tune = at_once(app, ui, &asks, now);
    kit::note(ui, ROUTER_NOTE);
    tune.map(|tune| RouteAsk::Tune { tune })
}

pub fn own_router(app: &mut App, ui: &mut Ui, now: &Tune) {
    if let Some(ask) = router(app, ui, "router", now) {
        app.act(Action::Router(Routing::Tune), Request::Route(ask));
    }
}

/// With what new agents of the room start.
pub fn new_agents(app: &mut App, ui: &mut Ui) {
    let now = match app.driving.new_agents() {
        Some(Ok(tune)) => tune.clone(),
        Some(Err(failure)) => {
            overlays::failure_lines(ui, failure);
            if ui.add(Button::new("Try again").small()).clicked() {
                app.driving.read_new_agents();
            }
            return;
        }
        None => {
            kit::faint(ui, "Asking");
            return;
        }
    };
    let busy = app.is_setting().then_some("It is being set");
    let asks = Lists {
        id: "new agents",
        usual: "What Claude Code uses there.",
        blocked: app.model.blocked().or(busy),
    };
    if let Some(tune) = at_once(app, ui, &asks, &now) {
        let ask = murmur_proto::DriveAsk::SetRoom { tune: tune.clone() };
        app.act(Doing::NewAgents(tune).into(), Request::Drive(ask));
    }
    kit::note(
        ui,
        "You can choose another one for each new agent. Agents that run keep what they have.",
    );
}

/// What it uses, as far as that is known.
pub fn uses(app: &App, seat: &Seat) -> String {
    let state = app.driving.state(seat).map(|state| &state.now);
    let tune = state.or_else(|| app.tuned(&seat.who).map(|tuned| &tuned.tune));
    tune.map_or_else(String::new, |tune| one_line(&tune.words(), 60))
}

/// Opens the sheet, or asks for the PIN first.
pub fn open(app: &mut App, seat: Seat, of: TuneOf) {
    let sheet = Overlay::Tune(Box::new(TuneSheet::new(seat.clone(), of)));
    if app.seat_is_locked(&seat) {
        app.overlay = Some(Overlay::Pin(PinPrompt::before(sheet)));
        return;
    }
    app.driving.read_again(&seat);
    app.overlay = Some(sheet);
}

/// In the head of a chat: what the agent uses, which opens the sheet.
pub fn button(app: &mut App, ui: &mut Ui, seat: &Seat, icon_only: bool) {
    let uses = uses(app, seat);
    let word = if uses.is_empty() { "Model" } else { &uses };
    let name = format!("Model and effort of {}: {word}", seat.who);
    let off = app.seat_is_off(seat);
    let button = Button::new(word).named(&name).icon(icons::GEAR);
    let button = button.tip("Model and effort").blocked(off.as_deref());
    let button = if icon_only {
        button.icon_only()
    } else {
        button
    };
    if ui.add(button).clicked() {
        open(app, seat.clone(), TuneOf::Agent);
    }
}

/// The same for one of its subagents.
pub fn subagent(app: &mut App, ui: &mut Ui, seat: &Seat, id: &str) {
    let state = app.driving.state(seat).map(|state| &state.subagents);
    let all = state.or_else(|| app.tuned(&seat.who).map(|tuned| &tuned.subagents));
    let words = all.and_then(|all| all.get(id)).map(Tune::words);
    let words = one_line(&words.unwrap_or_default(), 60);
    let word = if words.is_empty() { "Model" } else { &words };
    let off = app.seat_is_off(seat);
    let button = Button::new(word).icon(icons::GEAR).small();
    let button = button
        .tip("Model and effort of this subagent")
        .blocked(off.as_deref());
    if ui.add(button).clicked() {
        open(app, seat.clone(), TuneOf::Subagent(id.to_owned()));
    }
}

/// A part of the page about an agent.
pub fn part(app: &mut App, ui: &mut Ui, seat: &Seat) {
    let uses = uses(app, seat);
    let (subagents, commands) = match app.driving.state(seat) {
        Some(state) => (state.chosen.subagents.words(), state.commands.len()),
        None => (String::new(), 0),
    };
    let off = app.seat_is_off(seat);
    let who = &seat.who;
    let mut opens = None;
    let about = if uses.is_empty() {
        "Not known yet."
    } else {
        &uses
    };
    setting(ui, "Model and effort", about, |ui| {
        let name = format!("Change the model and effort of {who}");
        let button = Button::new("Change").named(&name).blocked(off.as_deref());
        if ui.add(button).clicked() {
            opens = Some(TuneOf::Agent);
        }
    });
    let about = match subagents.as_str() {
        "" => "They use their own.",
        words => words,
    };
    setting(ui, "Its subagents", about, |ui| {
        let name = format!("Change the model of the subagents of {who}");
        let button = Button::new("Change").named(&name).blocked(off.as_deref());
        if ui.add(button).clicked() {
            opens = Some(TuneOf::Subagents);
        }
    });
    let about = match commands {
        0 => "Type / in its chat to see them.".to_owned(),
        count => {
            let count = plural(count as u64, "command", "commands");
            format!("It has {count}. Type / in its chat.")
        }
    };
    let pressed = setting(ui, "Commands", &about, |ui| {
        let name = format!("Open the commands of {who}");
        ui.add(Button::new("Open the chat").named(&name)).clicked()
    });
    if pressed {
        let with = murmur_core::Recipient::Agent(who.clone());
        let draft = app.talk.drafts.entry(with.clone()).or_default();
        if draft.is_empty() {
            draft.text = "/".into();
        }
        app.open(with);
    } else if let Some(of) = opens {
        open(app, seat.clone(), of);
    }
}
