//! A file of a message or of the shared clipboard: a press opens it in the viewer.

use eframe::egui::{
    Align, CornerRadius, CursorIcon, Layout, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo,
};
use murmur_proto::Attachment;

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    look, text,
    theme::{self, Tone},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wish {
    Open,
    Save,
    /// Only for a part of what was copied last.
    Remove,
}

/// The picture, if it is one, has at most this `space`.
pub fn show(app: &App, ui: &mut Ui, file: &Attachment, space: Vec2) -> Option<Wish> {
    show_part(app, ui, file, space, false)
}

/// `is_last`: it is part of what was copied last, so it can be taken out.
pub fn show_part(
    app: &App,
    ui: &mut Ui,
    file: &Attachment,
    space: Vec2,
    is_last: bool,
) -> Option<Wish> {
    let mut wish = None;
    let name = text::one_line(file.title(), 80);
    if let Some(picture) = app.loaded.file(ui, file, space) {
        let id = picture.id.with("see");
        let press = ui.interact(picture.rect, id, Sense::click());
        let named = format!("Open the picture {name}");
        press.widget_info(|| WidgetInfo::labeled(Role::Button, true, &named));
        kit::focus_ring(ui, &press, theme::RADIUS);
        if press.on_hover_cursor(CursorIcon::ZoomIn).clicked() {
            wish = Some(Wish::Open);
        }
    }
    kit::small_controls(ui, |ui| {
        kit::right(ui, |ui| {
            let named = format!("Save {name}");
            let save = Button::new("Save").named(&named);
            let save = save.icon(icons::DOWNLOAD_SIMPLE).small().icon_only();
            if ui
                .add(save.tip(&named).blocked(app.model.blocked()))
                .clicked()
            {
                wish = Some(Wish::Save);
            }
            if is_last {
                let named = format!("Remove {name}");
                let remove = Button::new("Remove").named(&named);
                let remove = remove.icon(icons::TRASH).small().icon_only();
                let remove = remove.tip("Take it out of what you paste next");
                if ui.add(remove.blocked(app.model.blocked())).clicked() {
                    wish = Some(Wish::Remove);
                }
            }
            let size = Vec2::new(ui.available_width(), theme::pressable(ui, 32.0));
            let (rect, press) = ui.allocate_exact_size(size, Sense::click());
            let named = format!("Open {name}");
            press.widget_info(|| WidgetInfo::labeled(Role::Button, true, &named));
            let share = kit::warmth(ui, &press);
            let fill = theme::Palette::of(ui).raised.gamma_multiply(share);
            // The words begin where the text does, and the tone a little before them.
            let around = rect.expand2(Vec2::new(8.0, 0.0));
            let radius = CornerRadius::same(theme::RADIUS);
            ui.painter().rect_filled(around, radius, fill);
            let across = Layout::left_to_right(Align::Center);
            let mut inside = ui.new_child(UiBuilder::new().max_rect(rect).layout(across));
            let glyph = if file.is_text() {
                icons::TEXT_T
            } else {
                icons::FILE
            };
            kit::icon(&mut inside, glyph, theme::ICON, Tone::Plain);
            let line = look::attachment(file);
            kit::text(&mut inside, &line, theme::regular(theme::BODY), None);
            kit::focus_ring(ui, &press, theme::RADIUS);
            if press.on_hover_text(line).clicked() {
                wish = Some(Wish::Open);
            }
        });
    });
    wish
}
