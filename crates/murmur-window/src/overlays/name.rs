//! What the other Humans in the room call this one.

use eframe::egui::{Key, Ui};
use murmur_core::{Label, NameError, Named, check_name};
use murmur_proto::Request;

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Field},
};

pub struct Name {
    name: String,
    focused: bool,
}

impl Name {
    pub fn new(name: Option<&Label>) -> Self {
        Self {
            name: name.map_or_else(String::new, Label::to_string),
            focused: false,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, "Your name in this room") {
            return Next::Close;
        }
        kit::note(
            ui,
            "The other Humans see it, also next to your machines, agents and messages.",
        );
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when the name is refused.
        self.focused &= !enter;
        let field = Field::new("your name", "Your name, such as ann").show(ui, &mut self.name);
        focus_once(&mut self.focused, &field);
        let name = check_name(Named::Human, &self.name);
        let reason = name.as_ref().err().map(NameError::hint);
        let blocked = app.model.blocked().or(reason.as_deref());
        let (pressed, next) = super::buttons(ui, "Save", blocked);
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Ok(name) = name
        {
            app.act(Action::NameHuman(name.clone()), Request::NameHuman { name });
            return Next::Close;
        }
        next
    }
}
