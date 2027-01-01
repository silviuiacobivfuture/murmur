//! What is below the file: the other files, the size, and what can be done with it.

use eframe::egui::{Align, Id, Layout, Rect, Ui, UiBuilder, pos2, vec2};

use super::{Source, Then, Viewer, Want, edit::Edit, zoom::Zoom};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    theme,
    views::messages,
};

/// What stays together when there is not enough room for one line.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Group {
    Files,
    Place,
    Zoom,
    Steps,
    /// At the right end.
    Acts,
}

impl Viewer {
    pub(super) fn foot(&mut self, app: &mut App, ui: &mut Ui) {
        if self.asks.is_some() {
            return self.ask_line(ui);
        }
        let mut groups = Vec::new();
        if let Some(edit) = &mut self.edit {
            if edit.zoom().is_some() {
                groups.push(Group::Zoom);
            }
            groups.push(Group::Steps);
        } else {
            if self.files.len() > 1 {
                groups.push(Group::Files);
            }
            if let Some(content) = &mut self.content {
                if content.place().is_some() {
                    groups.push(Group::Place);
                }
                if content.zoom().is_some() {
                    groups.push(Group::Zoom);
                }
            }
        }
        groups.push(Group::Acts);
        self.lay(app, ui, &groups);
    }

    /// Puts the groups beside each other, and what does not fit in the next line.
    fn lay(&mut self, app: &mut App, ui: &mut Ui, groups: &[Group]) {
        let gap = if theme::is_narrow(ui.ctx()) {
            12.0
        } else {
            20.0
        };
        let (room, height) = (ui.available_width(), theme::control(ui).max(44.0));
        let corner = ui.cursor().min;
        let known =
            |ui: &Ui, group: Group| Id::unique(("viewer foot", group, ui.ctx().viewport_id()));
        let widths = groups.iter().map(|group| {
            let id = known(ui, *group);
            ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(150.0)
        });
        let widths: Vec<_> = widths.collect();
        let (mut left, mut top, mut is_new) = (0.0, 0.0, false);
        for (group, width) in groups.iter().zip(widths) {
            if left > 0.0 && left + width > room + 0.5 {
                (left, top) = (0.0, top + height);
            }
            let from = match group {
                Group::Acts => (room - width).max(left),
                _ => left,
            };
            // Wider than it is, so that its last words are not cut before it is measured.
            let place = Rect::from_min_size(corner + vec2(from, top), vec2(room, height));
            let builder = UiBuilder::new()
                .id_salt(group)
                .max_rect(place)
                .layout(Layout::left_to_right(Align::Center));
            let mut child = ui.new_child(builder);
            child.spacing_mut().item_spacing.x = 4.0;
            self.group(app, &mut child, *group);
            let now = child.min_rect().width();
            if (now - width).abs() > 0.5 {
                let id = known(ui, *group);
                ui.data_mut(|data| data.insert_temp(id, now));
                is_new = true;
            }
            left += width + gap;
        }
        if is_new {
            ui.ctx().request_discard("the foot has other widths");
            ui.ctx().request_repaint();
        }
        let end = pos2(corner.x + room, corner.y + top + height);
        ui.advance_cursor_after_rect(Rect::from_min_max(corner, end));
    }

    fn group(&mut self, app: &mut App, ui: &mut Ui, group: Group) {
        match group {
            Group::Files => self.files_line(ui),
            Group::Place => {
                let place = self.content.as_ref().and_then(|content| content.place());
                kit::faint(ui, place.unwrap_or_default());
            }
            Group::Zoom => {
                let edit = self.edit.as_mut().and_then(Edit::zoom);
                let zoom = match edit {
                    Some(zoom) => Some(zoom),
                    None => self.content.as_mut().and_then(|content| content.zoom()),
                };
                if let Some(zoom) = zoom {
                    zoom_line(ui, zoom);
                }
            }
            Group::Steps => self.steps_line(ui),
            Group::Acts if self.edit.is_some() => self.edit_acts(app, ui),
            Group::Acts => self.view_acts(app, ui),
        }
    }

    fn files_line(&mut self, ui: &mut Ui) {
        let before = Button::new("The file before").icon(icons::CARET_LEFT);
        let before = before.icon_only().tip("The file before (left arrow)");
        if ui.add(before).clicked() {
            self.step_file(-1);
        }
        kit::faint(ui, format!("File {} of {}", self.at + 1, self.files.len()));
        let next = Button::new("The next file").icon(icons::CARET_RIGHT);
        let next = next.icon_only().tip("The next file (right arrow)");
        if ui.add(next).clicked() {
            self.step_file(1);
        }
    }

    fn view_acts(&mut self, app: &mut App, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = if theme::is_small(ui) { 12.0 } else { 16.0 };
        let turn = self.content.as_ref().and_then(|content| content.turn());
        if let Some(words) = turn
            && ui.add(Button::new(words)).clicked()
        {
            if let Some(content) = &mut self.content {
                content.turn_over();
            }
            self.find_now(app, ui);
        }
        if self
            .content
            .as_ref()
            .is_some_and(|content| content.can_edit())
        {
            let words = if self.is_busy { "Opening" } else { "Edit" };
            let edit = Button::new(words).icon(icons::PENCIL_SIMPLE);
            let blocked = self.is_busy.then_some("It is opening");
            let response = ui.add(edit.blocked(blocked));
            if self.wants == Some(Want::Edit) {
                self.wants = None;
                // A ring there says nothing to somebody with a mouse.
                if super::stage::by_key(ui) {
                    response.request_focus();
                }
            }
            if response.clicked() {
                self.start_edit(app, ui);
            }
        }
        if let Some(Source::Sent(file)) = self.file() {
            let save = Button::new("Save").icon(icons::DOWNLOAD_SIMPLE);
            if ui.add(save.blocked(app.model.blocked())).clicked() {
                messages::save(app, file);
            }
        }
    }

    fn steps_line(&mut self, ui: &mut Ui) {
        let Some(edit) = &mut self.edit else {
            return;
        };
        let none = (!edit.can_undo()).then_some("Nothing to undo");
        let undo = Button::new("Undo").tip("Undo (Ctrl+Z)").blocked(none);
        if ui.add(undo).clicked() {
            edit.step(true);
        }
        if let Some(is_seen) = edit.preview() {
            let words = if is_seen { "Write" } else { "Preview" };
            if ui.add(Button::new(words)).clicked()
                && let Edit::Prose(prose, _) = edit
            {
                prose.preview();
            }
        }
    }

    fn edit_acts(&mut self, app: &mut App, ui: &mut Ui) {
        let is_small = theme::is_small(ui);
        ui.spacing_mut().item_spacing.x = if is_small { 8.0 } else { 16.0 };
        if ui.add(Button::new("Stop editing")).clicked() {
            self.leave(Then::StopEditing);
        }
        let none = match () {
            () if self.is_busy => Some("The new file is being made"),
            () if !self.is_changed() => Some("Nothing is changed yet"),
            () => None,
        };
        let save = Button::new("Save a copy")
            .icon(icons::DOWNLOAD_SIMPLE)
            .blocked(none);
        let save = match &self.goal {
            None => save.primary(),
            Some(_) if is_small => save.icon_only().tip("Save a copy"),
            Some(_) => save,
        };
        if ui.add(save).clicked() {
            let folder = app.save_folder();
            self.finish_edit(ui.ctx(), Some(folder));
        }
        if let Some(goal) = &self.goal {
            let blocked = none.or_else(|| goal.blocked(app));
            let attach = Button::new(goal.word()).primary().blocked(blocked);
            if ui.add(attach).clicked() {
                self.finish_edit(ui.ctx(), None);
            }
        }
    }

    /// In place of the foot, once, if changes would be lost.
    fn ask_line(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.set_min_height(44.0);
            ui.spacing_mut().item_spacing.x = 16.0;
            let words = "Your changes are not attached. Leave them?";
            kit::text(ui, words, theme::medium(theme::BODY), None);
            let keep = ui.add(Button::new("Keep editing"));
            if self.wants == Some(Want::Stay) {
                self.wants = None;
                keep.request_focus();
            }
            if keep.clicked() {
                self.stay();
            }
            if ui.add(Button::new("Leave the changes").danger()).clicked()
                && let Some(then) = self.asks
            {
                self.leave_now(then);
            }
        });
    }
}

fn zoom_line(ui: &mut Ui, zoom: &mut Zoom) {
    ui.spacing_mut().item_spacing.x = 2.0;
    let sign = |ui: &mut Ui, sign: &str, name: &str, tip: &str| {
        ui.add(Button::new(sign).named(name).tip(tip)).clicked()
    };
    if sign(ui, "−", "Smaller", "Smaller (-)") {
        zoom.smaller();
    }
    let words = zoom.words();
    let name = format!("{words}. Show all of it");
    let all = Button::new(&words).named(&name).tip("Show all of it (0)");
    // The signs stay where they are while the number changes.
    let size = vec2(64.0, theme::control(ui));
    let centre = Layout::centered_and_justified(eframe::egui::Direction::LeftToRight);
    let all = ui.allocate_ui_with_layout(size, centre, |ui| ui.add(all));
    if all.inner.clicked() {
        zoom.all();
    }
    if sign(ui, "+", "Larger", "Larger (+)") {
        zoom.larger();
    }
}
