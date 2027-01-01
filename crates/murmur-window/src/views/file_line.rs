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
}

/// The picture, if it is one, has at most this `space`.
pub fn show(app: &App, ui: &mut Ui, file: &Attachment, space: Vec2) -> Option<Wish> {
    let mut wish = None;
    let name = text::one_line(&file.name, 80);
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
            kit::icon(&mut inside, icons::FILE, theme::ICON, Tone::Plain);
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
