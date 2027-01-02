//! Shows what is lost or replaced before the Human does it.

use eframe::egui::Ui;
use murmur_proto::Request;

use super::Next;
use crate::{
    action::Action,
    app::App,
    kit::{Answer, Ask, Asking, Change},
};

/// What the sheet says, and what a yes does.
pub struct AskFirst {
    pub title: String,
    /// Each thing that changes, with what it was and what it will be.
    pub changes: Vec<[String; 3]>,
    /// What it means, with a title.
    pub effects: Option<(String, Vec<String>)>,
    /// What it brings, in parts with a title.
    pub parts: Vec<(&'static str, Vec<String>)>,
    /// One thing more that it means, with a title.
    pub also: Option<(&'static str, &'static str)>,
    pub rest: Option<&'static str>,
    /// A text to type first, and what has that name.
    pub typed: Option<(String, &'static str)>,
    /// The machine that does it.
    pub on: Option<String>,
    pub yes: &'static str,
    pub is_danger: bool,
    /// The ID of the room that it is done in, if that is not the shown one.
    pub room: Option<String>,
    pub then: (Action, Request),
    pub asking: Asking,
}

impl AskFirst {
    pub fn new(title: String, yes: &'static str, action: Action, request: Request) -> Self {
        Self {
            title,
            changes: Vec::new(),
            effects: None,
            parts: Vec::new(),
            also: None,
            rest: None,
            typed: None,
            on: None,
            yes,
            is_danger: true,
            room: None,
            then: (action, request),
            asking: Asking::default(),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let lines: Vec<_> = self.effects.iter().flat_map(|(_, lines)| lines).collect();
        let lines: Vec<_> = lines.iter().map(|line| line.as_str()).collect();
        let effects = self.effects.as_ref();
        let also = self.also.map(|(title, line)| (title, [line]));
        let also = also.as_ref().map(|(title, line)| (*title, line.as_slice()));
        let parts: Vec<(_, Vec<_>)> = self
            .parts
            .iter()
            .map(|(title, lines)| (*title, lines.iter().map(String::as_str).collect()))
            .collect();
        let parts = parts
            .iter()
            .map(|(title, lines)| (*title, lines.as_slice()));
        let effects: Vec<_> = effects
            .map(|(title, _)| (title.as_str(), lines.as_slice()))
            .into_iter()
            .chain(also)
            .chain(parts)
            .collect();
        let changes = self.changes.iter();
        let changes: Vec<_> = changes
            .map(|[what, from, to]| Change { what, from, to })
            .collect();
        let ask = Ask {
            title: &self.title,
            changes: &changes,
            effects: &effects,
            rest: self.rest,
            typed: self.typed.as_ref().map(|(name, of)| (name.as_str(), *of)),
            on: self.on.as_deref(),
            yes: self.yes,
            is_danger: self.is_danger,
            blocked: app.model.blocked(),
            ..Ask::default()
        };
        match ask.show(ui, &mut self.asking) {
            Some(Answer::Yes) => {
                let (action, request) = self.then.clone();
                app.act_for(self.room.clone(), action, request);
                Next::Close
            }
            Some(_) => Next::Close,
            None => Next::Stay,
        }
    }
}
