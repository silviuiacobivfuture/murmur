//! The model and the effort of an agent, of all its subagents, or of one of them.

use eframe::egui::Ui;
use murmur_proto::{AgentState, DriveWay, FOOTER_NOTE, MODEL_NOTE, Tune, TuneOf};

use super::{Next, failure_lines};
use crate::{
    app::App,
    driving::Seat,
    icons,
    kit::{self, Button},
    share::words,
    theme::Tone,
    views::tuning::{Edit, Lists, lists},
};

pub struct TuneSheet {
    seat: Seat,
    of: TuneOf,
    /// Once the Human chose something.
    edit: Option<Edit>,
}

fn chosen(state: &AgentState, of: &TuneOf) -> Tune {
    match of {
        TuneOf::Agent => state.chosen.agent.clone(),
        TuneOf::Subagents => state.chosen.subagents.clone(),
        TuneOf::Subagent(id) => state.chosen.each.get(id).cloned().unwrap_or_default(),
    }
}

impl TuneSheet {
    pub fn new(seat: Seat, of: TuneOf) -> Self {
        Self {
            seat,
            of,
            edit: None,
        }
    }

    /// Why nothing can be chosen, and what to do in place of it.
    fn cannot(&self, app: &App, way: DriveWay) -> Option<String> {
        if way == DriveWay::Live {
            return None;
        }
        if self.of != TuneOf::Agent {
            let why = "Subagents can only be set while the Claude of their agent runs the part \
                       of murmur for it. Run claude update there, and restart the agent.";
            return Some(why.into());
        }
        if let Some(key) = &self.seat.shared {
            let one = app.shares.one(key);
            let owner = one.map_or_else(|| words::person(None), |one| one.owner());
            return Some(format!(
                "Only {owner} can set it. The agent has to start again for that."
            ));
        }
        let why = "murmur cannot set it in this Claude. Type /model or /effort in the terminal \
                   of the agent.";
        (way == DriveWay::Terminal).then(|| why.into())
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let who = &self.seat.who;
        let title = match self.of {
            TuneOf::Agent => format!("Model and effort: {who}"),
            TuneOf::Subagents => format!("Model of its subagents: {who}"),
            TuneOf::Subagent(_) => format!("Model of this subagent: {who}"),
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let known = app.driving.of(&self.seat);
        let failure = known.and_then(|known| known.failure.clone());
        let Some(state) = known.and_then(|known| known.state.clone()) else {
            match failure {
                None => kit::loading(ui, "Asking what it uses"),
                Some(failure) => {
                    failure_lines(ui, &failure);
                    if ui.add(Button::new("Try again")).clicked() {
                        app.driving.read_again(&self.seat);
                    }
                }
            }
            return Next::Stay;
        };
        let before = chosen(&state, &self.of);
        let uses = match &self.of {
            TuneOf::Agent => state.now.words(),
            TuneOf::Subagents => before.words(),
            TuneOf::Subagent(id) => state
                .subagents
                .get(id)
                .map_or_else(String::new, Tune::words),
        };
        let uses = match uses.as_str() {
            "" => "murmur does not know what it uses now.".into(),
            uses => format!("It uses {} now.", crate::text::one_line(uses, 80)),
        };
        kit::note(ui, uses);
        let cannot = self.cannot(app, state.way);
        let usual = match self.of {
            TuneOf::Agent => "What Claude Code uses there.",
            _ => "What the agent and its kind of subagent say.",
        };
        let edit = self.edit.get_or_insert_with(|| Edit::of(&before));
        let asks = Lists {
            id: "tune",
            usual,
            blocked: cannot.as_deref(),
        };
        lists(ui, &asks, edit);
        match &cannot {
            Some(why) => {
                kit::sign(ui, icons::WARNING, why, Tone::Warn);
            }
            None => notes(ui, state.way, &self.of),
        }
        if self.of == TuneOf::Agent
            && self.seat.shared.is_none()
            && ui
                .add(
                    Button::new("Its subagents")
                        .icon(icons::TREE_STRUCTURE)
                        .small(),
                )
                .clicked()
        {
            self.of = TuneOf::Subagents;
            self.edit = None;
            return Next::Stay;
        }
        let edit = edit.clone();
        let busy = app.is_setting().then_some("It is being set");
        let same = (edit.tune == before).then_some("Nothing is different");
        let blocked = app.model.blocked().or(cannot.as_deref());
        let blocked = blocked.or(busy).or(edit.why_not()).or(same);
        let (pressed, next) = super::parts::buttons(ui, "Set", blocked);
        if pressed && blocked.is_none() {
            app.set_tune(self.seat.clone(), self.of.clone(), edit.tune);
            return Next::Close;
        }
        next
    }
}

fn notes(ui: &mut Ui, way: DriveWay, of: &TuneOf) {
    kit::note(
        ui,
        match way {
            DriveWay::Live => "It counts from the next step on. Nothing stops.",
            _ => {
                "The agent has to start again for this. It keeps its conversation, and murmur \
                 asks you first."
            }
        },
    );
    if *of == TuneOf::Agent {
        kit::note(ui, MODEL_NOTE);
        if way == DriveWay::Live {
            kit::note(ui, FOOTER_NOTE);
        }
    }
}
