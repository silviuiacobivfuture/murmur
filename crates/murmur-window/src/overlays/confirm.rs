//! Asks before something is lost.

use eframe::egui::{Ui, ViewportCommand};
use murmur_proto::Request;

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button},
    text, theme,
};

enum Then {
    Act(Box<(Action, Request)>),
    Quit,
}

pub struct Confirm {
    title: String,
    body: String,
    button: &'static str,
    then: Then,
    focused: bool,
}

impl Confirm {
    pub fn act(
        title: String,
        body: String,
        button: &'static str,
        action: Action,
        request: Request,
    ) -> Self {
        Self {
            title,
            body,
            button,
            then: Then::Act(Box::new((action, request))),
            focused: false,
        }
    }

    pub fn quit(count: usize) -> Self {
        let unsent = text::plural(count as u64, "message that is", "messages that are");
        Self {
            title: "Close and discard what you wrote?".into(),
            body: format!("You have {unsent} not sent yet. Closing the window discards it."),
            button: "Discard and close",
            then: Then::Quit,
            focused: false,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, &self.title) {
            return Next::Close;
        }
        kit::note(ui, &self.body);
        ui.add_space(8.0);
        let blocked = match self.then {
            Then::Act(_) => app.model.blocked(),
            Then::Quit => None,
        };
        let mut next = Next::Stay;
        kit::line(ui, theme::CONTROL, |ui| {
            kit::right(ui, |ui| {
                let go = Button::new(self.button).danger().blocked(blocked);
                if ui.add(go).clicked() {
                    self.confirm(app, ui);
                    next = Next::Close;
                }
                // The safe choice has the focus, so Enter loses nothing.
                let cancel = ui.add(Button::new("Cancel"));
                focus_once(&mut self.focused, &cancel);
                if cancel.clicked() {
                    next = Next::Close;
                }
            });
        });
        next
    }

    fn confirm(&self, app: &mut App, ui: &Ui) {
        match &self.then {
            Then::Act(both) => {
                app.act(both.0.clone(), both.1.clone());
            }
            Then::Quit => {
                app.forget_drafts();
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}
