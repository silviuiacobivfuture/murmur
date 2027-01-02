//! Short ways: a text for the shared clipboard, and an agent that goes on with one press.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use eframe::egui::Ui;
use murmur_core::{Address, Recipient};
use murmur_proto::{Failure, Request, Sender};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    logs::Tab,
    look,
    overlays::Overlay,
    views::starts::{self, Runs},
};

/// How long murmur waits before it says that nothing happened.
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Way {
    /// A text for the clipboard, and how to paste it on this machine.
    Text { paste: String },
    /// An agent, after the stop at this time.
    GoOn { agent: Address, stop: u64 },
    /// One part of what was copied last, by its name, was taken out. Else all of it.
    Uncopy(Option<String>),
}

impl From<Way> for Action {
    fn from(way: Way) -> Self {
        Self::Way(way)
    }
}

impl Way {
    pub fn failed(&self) -> String {
        match self {
            Self::Text { .. } => "The text was not put on the clipboard".into(),
            Self::GoOn { agent, .. } => format!("{agent} was not asked to go on"),
            Self::Uncopy(_) => "The shared clipboard is unchanged".into(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Text { paste } => format!("Shared. {paste}"),
            Self::GoOn { agent, .. } => format!("Asked {agent} to go on"),
            Self::Uncopy(Some(name)) => format!("Removed {name}"),
            Self::Uncopy(None) => "The shared clipboard is empty".into(),
        }
    }
}

/// Which agents were asked to go on: after which stop, and when.
#[derive(Default)]
pub struct Asked(HashMap<Address, (u64, Instant)>);

impl App {
    /// How a text gets from the shared clipboard to a program, with the keys of this machine.
    pub(crate) fn how_to_paste(&self) -> String {
        let mut keys = self.options.hotkeys.iter();
        match keys.find(|(_, what)| what.starts_with("Get ")) {
            Some((keys, _)) => {
                format!("On a computer with the same keys, press {keys} to paste it")
            }
            None => "On a computer, open Clipboard and press Copy".into(),
        }
    }

    pub(crate) fn share_text(&mut self, text: String) {
        let paste = self.how_to_paste();
        self.act(Way::Text { paste }.into(), Request::CopyText { text });
    }

    /// Returns the failure if it still has to be shown.
    pub(crate) fn way_refused(&mut self, way: &Way, failure: Failure) -> Option<Failure> {
        match &mut self.overlay {
            Some(Overlay::ShareText(sheet)) if matches!(way, Way::Text { .. }) => {
                sheet.refused(failure);
                None
            }
            _ => Some(failure),
        }
    }

    pub(crate) fn way_done(&mut self, way: Way) {
        match way {
            Way::Text { .. } => {
                let is_sent = |open: &mut Overlay| matches!(open, Overlay::ShareText(sheet) if sheet.is_sent());
                self.overlay.take_if(is_sent);
            }
            Way::GoOn { agent, stop } => {
                self.asked_on.0.insert(agent, (stop, Instant::now()));
            }
            Way::Uncopy(_) => {}
        }
    }

    fn ask_to_go_on(&mut self, agent: &Address, stop: u64, text: &str) {
        let way = Way::GoOn {
            agent: agent.clone(),
            stop,
        };
        // Not `Action::Send`, which would take what the Human has written there.
        let request = Request::Send {
            from: Sender::User,
            to: Recipient::Agent(agent.clone()),
            text: text.into(),
            files: Vec::new(),
            reply_to: None,
            why: String::new(),
            next: String::new(),
            together: false,
        };
        self.act(way.into(), request);
    }
}

/// What was pressed for an agent that stopped or does not answer.
pub enum Press {
    GoOn {
        who: Address,
        stop: u64,
        text: &'static str,
    },
    Show(Address),
    /// The part of the log that is about it.
    Log(Tab),
}

impl Press {
    pub fn carry_out(self, app: &mut App) {
        match self {
            Self::GoOn { who, stop, text } => app.ask_to_go_on(&who, stop, text),
            Self::Show(who) => app.show_window(who),
            Self::Log(tab) => app.open_log(tab, None),
        }
    }
}

/// What can be done for an agent that stopped, if it did.
pub fn go_on(app: &App, ui: &mut Ui, who: &Address) -> Option<Press> {
    let (machine, agent) = app.model.agent(who)?;
    let stopped = look::stopped(machine, agent)?;
    let is_hidden = starts::runs(machine, agent) == Some(Runs::Hidden);
    // Words do not help before somebody signed in.
    let is_signed_out = stopped.kind == "authentication_failed";
    if is_signed_out && !is_hidden {
        return None;
    }
    let title = app.model.title(who);
    let asked = app.asked_on.0.get(who);
    let asked = asked.filter(|(stop, _)| *stop == stopped.at);
    let is_sending = app
        .pending
        .values()
        .any(|one| matches!(&one.action, Action::Way(Way::GoOn { agent, .. }) if agent == who));
    let rest = asked.map(|(_, at)| PATIENCE.saturating_sub(at.elapsed()));
    let is_waiting = is_sending || rest.is_some_and(|rest| !rest.is_zero());
    if let Some(rest) = rest.filter(|rest| !rest.is_zero()) {
        ui.ctx().request_repaint_after(rest);
    }
    let is_silent = rest.is_some() && !is_waiting;
    if is_silent {
        kit::note(ui, format!("{title} did not go on. Look at its window."));
    }
    let (label, text) = match stopped.kind.as_str() {
        "max_output_tokens" => (
            "Go on in smaller steps",
            "Go on where you stopped, in smaller steps.",
        ),
        _ => ("Go on", "Go on where you stopped."),
    };
    let blocked = app.model.blocked();
    let mut press = None;
    kit::small_controls(ui, |ui| {
        if !is_signed_out {
            let waits = is_waiting.then_some("murmur waits for the agent");
            let word = if is_waiting {
                "Asked it to go on"
            } else {
                label
            };
            let name = format!("{word}: {title}");
            let button = Button::new(word).named(&name).small();
            if ui.add(button.blocked(blocked.or(waits))).clicked() {
                press = Some(Press::GoOn {
                    who: who.clone(),
                    stop: stopped.at,
                    text,
                });
            }
        }
        if is_hidden && (is_signed_out || is_silent) {
            let name = format!("Show the window of {title}");
            let button = Button::new("Show its window").named(&name).small();
            let button = button.icon(icons::DESKTOP).blocked(blocked);
            if ui.add(button).clicked() {
                press = Some(Press::Show(who.clone()));
            }
        }
    });
    press
}
