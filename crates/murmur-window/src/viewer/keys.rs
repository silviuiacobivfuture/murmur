//! The keys of the viewer. Escape closes the question, then the search, then the editing,
//! and then the viewer.

use eframe::egui::{Event, FocusDirection, Id, Key, Modifiers, Ui};

use super::{Then, Viewer, paper::Paper, zoom::Zoom};
use crate::app::App;

fn find_field() -> Id {
    Id::unique(("field", "viewer find"))
}

fn zoom_key(zoom: Option<&mut Zoom>, key: Key) -> bool {
    let Some(zoom) = zoom else {
        return false;
    };
    match key {
        Key::Plus | Key::Equals => zoom.larger(),
        Key::Minus => zoom.smaller(),
        Key::Num0 => zoom.all(),
        _ => return false,
    }
    true
}

impl Viewer {
    /// Takes the keys that are for it, before any widget gets them.
    pub(super) fn take_keys(&mut self, app: &App, ui: &Ui) {
        if eframe::egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let pressed: Vec<(Key, Modifiers)> = ui.input(|input| {
            let keys = input.events.iter().filter_map(|event| match event {
                Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            });
            keys.collect()
        });
        for (key, modifiers) in pressed {
            if !self.key(app, ui, key, modifiers) {
                continue;
            }
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    !matches!(event, Event::Key { key: other, modifiers: with, .. }
                        if *other == key && *with == modifiers)
                });
            });
            // The arrows would also go to the next button.
            ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
            ui.ctx().request_repaint();
        }
    }

    /// Returns whether the key was used.
    fn key(&mut self, app: &App, ui: &Ui, key: Key, with: Modifiers) -> bool {
        if self.asks.is_some() {
            if key == Key::Escape {
                self.stay();
            }
            return key == Key::Escape;
        }
        if self.edit.is_some() {
            return self.edit_key(ui, key, with);
        }
        let content = self.content.as_ref();
        if key == Key::F && with.command && content.is_some_and(|content| content.can_find()) {
            self.open_find();
            return true;
        }
        if ui.memory(|memory| memory.has_focus(find_field())) {
            if key == Key::Enter {
                self.step_find(if with.shift { -1 } else { 1 });
            }
            return key == Key::Enter;
        }
        if key == Key::Escape {
            match self.find {
                Some(_) => self.close_find(app, ui),
                None => self.leave(Then::Close),
            }
            return true;
        }
        if with.command || with.ctrl || with.alt {
            return false;
        }
        self.move_key(ui, key)
    }

    fn edit_key(&mut self, ui: &Ui, key: Key, with: Modifiers) -> bool {
        let Some(edit) = &mut self.edit else {
            return false;
        };
        let is_again = key == Key::Y || (key == Key::Z && with.shift);
        // A field of its own, such as the one for a text on a picture, has its own Undo.
        if with.command && matches!(key, Key::Z | Key::Y) && !Paper::is_writing(ui) {
            edit.step(!is_again);
            return true;
        }
        if with.command || with.ctrl || with.alt {
            return false;
        }
        if edit.key(ui, key, with.shift) {
            return true;
        }
        if key == Key::Escape {
            self.leave(Then::StopEditing);
            return true;
        }
        !ui.ctx().text_edit_focused() && zoom_key(edit.zoom(), key)
    }

    fn move_key(&mut self, ui: &Ui, key: Key) -> bool {
        if self
            .content
            .as_mut()
            .is_some_and(|content| content.key(ui, key))
        {
            return true;
        }
        let stage = self.content.as_mut().and_then(|content| content.stage());
        if matches!(key, Key::ArrowLeft | Key::ArrowRight) {
            // What is wider than the sheet moves sideways first.
            if let Some(stage) = stage
                && stage.is_wide()
                && stage.has_keys(ui)
            {
                return stage.key(key);
            }
            self.step_file(if key == Key::ArrowRight { 1 } else { -1 });
            return true;
        }
        if stage.is_some_and(|stage| stage.key(key)) {
            return true;
        }
        zoom_key(
            self.content.as_mut().and_then(|content| content.zoom()),
            key,
        )
    }
}
