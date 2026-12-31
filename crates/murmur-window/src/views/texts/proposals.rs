//! Proposals of agents and of other people for a text of this Human. Nothing counts
//! before the yes.

use eframe::egui::{Id, Ui};
use murmur_proto::{Author, ContextAsk, ContextProposal, ContextWay, MAX_CONTEXT_NOTE};

use super::{doc, main_if_narrow, plain, sign};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked},
    text::{self, one_line},
    texts::{Tab, Telling},
    theme::{self, Tone},
};

/// Who asks, by the names that murmur knows.
pub fn proposer(one: &ContextProposal) -> String {
    let who = match (&one.by, &one.human) {
        (Author::Agent(agent), _) => format!("{agent}@{}", one.machine),
        (Author::Human, None) => "You".into(),
        _ => format!("somebody on {}", one.machine),
    };
    match &one.human {
        Some(human) => format!("{} ({who})", one_line(human.as_str(), 64)),
        None => who,
    }
}

/// What the Human pressed.
#[derive(Clone, Copy)]
enum Pressed {
    No,
    Change,
    Yes,
}

impl App {
    /// Opens the text that a proposal is about, with it.
    pub(crate) fn open_proposal(&mut self, one: &ContextProposal) {
        let tab = match one.is_yours {
            true => Tab::Proposals,
            false => Tab::Text,
        };
        self.open_text(one.of.clone(), Some(tab));
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let of = app.texts.of.clone();
    for one in app.texts.to_decide(&of) {
        ui.push_id((one.id.author.0, one.id.sequence), |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            proposal(app, ui, &one);
            ui.add_space(24.0);
        });
    }
}

fn proposal(app: &mut App, ui: &mut Ui, one: &ContextProposal) {
    let who = proposer(one);
    let what = match one.way {
        ContextWay::Add => "something more",
        ContextWay::Replace => "another text",
    };
    let title = format!("{who} proposes {what}");
    sign(ui, icons::HAND_PALM, Tone::Warn, &title, false);
    kit::faint(ui, text::when(one.at, text::now()));
    if one.why.is_empty() {
        kit::details(ui, "They gave no reason.");
    } else {
        kit::details(ui, "Why, in their words");
        plain(ui, &one.why);
    }
    let warning = match one.human {
        Some(_) => "Another person wrote this. Say yes only if you want it yourself.",
        None => "An agent wrote this. Say yes only if you want it yourself.",
    };
    sign(ui, icons::WARNING, Tone::Warn, warning, true);

    let blocked = app.model.blocked();
    let doc = doc(app);
    let most = doc.most();
    let answer = doc.answers.entry(one.id).or_default();
    let result = one.result.clone().unwrap_or_default();
    match &mut answer.text {
        None => kit::diff(ui, one.now.as_deref().unwrap_or_default(), &result),
        Some(typed) => {
            let label = "The whole text after your yes";
            kit::text(ui, label, theme::medium(theme::BODY), None);
            let id = Id::unique(("changed", one.id.sequence));
            kit::lines_field(ui, id, label, typed, 8);
        }
    }
    let whole = answer.text.as_ref().unwrap_or(&result);
    let is_long = whole.chars().count() > most;
    if is_long {
        let long = format!("At most {most} characters");
        sign(ui, icons::WARNING, Tone::Bad, &long, true);
    }
    Checked::new(("text note", one.id.sequence), "Your answer to them")
        .help(Some("You can leave it empty."))
        .show(ui, &mut answer.note);
    let is_wordy = answer.note.trim().chars().count() > MAX_CONTEXT_NOTE;
    let wordy = is_wordy.then_some("Your answer is too long");
    let long = is_long.then_some("The text is too long");
    let is_changing = answer.text.is_some();
    let change = match is_changing {
        true => "Show what changes",
        false => "Change it first",
    };
    let mut pressed = None;
    kit::controls(ui, |ui| {
        if ui
            .add(Button::new("Say no").blocked(blocked.or(wordy)))
            .clicked()
        {
            pressed = Some(Pressed::No);
        }
        if ui.add(Button::new(change)).clicked() {
            pressed = Some(Pressed::Change);
        }
        let yes = main_if_narrow(ui, Button::new("Accept it").icon(icons::CHECK));
        if ui.add(yes.blocked(blocked.or(wordy).or(long))).clicked() {
            pressed = Some(Pressed::Yes);
        }
    });
    let note = answer.note.trim().to_owned();
    let id = one.id;
    let typed = answer.text.clone().filter(|typed| *typed != result);
    match pressed {
        None => {}
        // What was typed stays.
        Some(Pressed::Change) if is_changing => answer.kept = answer.text.take(),
        Some(Pressed::Change) => answer.text = Some(answer.kept.take().unwrap_or(result)),
        Some(Pressed::No) => {
            let telling = Telling::No(app.text_key(), id, who);
            app.on_text(telling, ContextAsk::Refuse { id, note });
        }
        Some(Pressed::Yes) => {
            let ask = ContextAsk::Accept {
                id,
                over: one.over.clone(),
                text: typed,
                note,
            };
            app.on_text(Telling::Yes(app.text_key(), id), ask);
        }
    }
}
