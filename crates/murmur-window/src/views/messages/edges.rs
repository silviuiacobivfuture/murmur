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
    if app.model.history.has_older()
        && let Some(failure) = app.model.history.failure.clone()
    {
        failed(app, ui, &failure);
        return;
    }
    if app.model.history.has_older() {
        load_older(app);
        kit::loading(ui, "Looking for earlier messages");
        return;
    }
    let title = format!("No messages with {} yet", app.model.readers(with));
    kit::empty(
        ui,
        icons::CHAT_TEXT,
        &title,
        "Write below. Your own messages are delivered without approval, unless the agent's \
         policy is Inbox or Block.",
    );
}

/// Why no earlier messages came, and the way to try again.
pub(super) fn failed(app: &mut App, ui: &mut Ui, failure: &Failure) {
    crate::overlays::failure_lines(ui, failure);
    let again = Button::new("Load earlier messages").small();
    if ui.add(again.blocked(app.model.blocked())).clicked() {
        app.model.history.failure = None;
        load_older(app);
    }
}

pub fn load_older(app: &mut App) {
    let history = &app.model.history;
    // After an error it is up to the Human to try again.
    if history.loading || history.failure.is_some() || !app.model.is_online() {
        return;
    }
    if let Some(before) = app.model.history.oldest() {
        app.model.history.loading = app.link.older(before);
    }
}

/// Asks the daemon to write a file into the Human's folder. The daemon chooses
/// the final name, so the sender's name is never used as a path here.
pub fn save(app: &mut App, file: &Attachment) {
    let folder = app.save_folder();
    save_to(app, file, &folder);
}

fn save_to(app: &mut App, file: &Attachment, folder: &Path) {
    app.act_for(
        app.loaded.room_of(&file.hash),
        Action::Save(text::one_line(&file.name, 80)),
        Request::SaveFile {
            hash: file.hash,
            folder: folder.to_owned(),
            packed: false,
        },
    );
}
