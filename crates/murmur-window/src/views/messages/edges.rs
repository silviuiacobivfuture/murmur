//! What stands at the end of the list, and what stands there without messages.

use super::*;

/// The button to the newest message, above the list. It says how many are new.
pub(super) fn jump(app: &App, ui: &mut Ui, with: &Recipient, layout: &mut Heights, list: Rect) {
    let label = match app.unread(with).1 {
        0 => "Newest".to_owned(),
        count => format!("{count} new"),
    };
    let size = Vec2::new(200.0, 44.0);
    let place = Rect::from_min_size(list.right_bottom() - size - Vec2::new(8.0, 8.0), size);
    let layout_of = Layout::right_to_left(Align::Center);
    let builder = UiBuilder::new().max_rect(place).layout(layout_of);
    ui.scope_builder(builder, |ui| {
        let frame = Frame::new()
            .fill(Palette::of(ui).raised)
            .corner_radius(22)
            .shadow(ui.visuals().popup_shadow)
            .inner_margin(Margin::symmetric(10, 2));
        frame.show(ui, |ui| {
            let button = Button::new(&label).icon(icons::ARROW_DOWN);
            let button = button.named("To the newest message").small();
            if ui.add(button.tip("To the newest message (G)")).clicked() {
                (layout.is_reading, layout.is_away) = (false, false);
                ui.ctx().request_repaint();
            }
        });
    });
}

pub(super) fn none(app: &mut App, ui: &mut Ui, with: &Recipient) {
    if !app.model.history.loaded {
        kit::loading(ui, "Loading messages");
        return;
    }
    if app.model.history.has_older() {
        load_older(app);
        kit::loading(ui, "Looking for earlier messages");
        return;
    }
    let title = format!("No messages with {} yet", app.model.words_of(with));
    kit::empty(
        ui,
        icons::CHAT_TEXT,
        &title,
        "Write below. Your own messages are delivered without approval, unless the agent's \
         policy is Inbox or Block.",
    );
}
