//! Where a single message is drawn, how high it is, and whether the keys are in it.

use super::*;

/// The id does not depend on which others are drawn, or the keys would lose a message
/// while the list moves.
pub(super) fn part(ui: &Ui, entry: &Entry, place: Rect) -> UiBuilder {
    let id = ui.scope_id().with(entry.id());
    UiBuilder::new().scope_id(id).max_rect(place)
}

/// Whether the focus is in a message, and then whether that can be seen.
pub(super) fn has_keys(ui: &Ui, message: Rect) -> Option<bool> {
    let focused = ui.memory(|memory| memory.focused())?;
    let place = ui.ctx().read_response(focused)?;
    // A button hangs over the edge, so its middle counts.
    let is_here = place.layer_id == ui.layer_id() && message.contains(place.rect.center());
    is_here.then(|| ui.clip_rect().expand(1.0).contains_rect(place.rect))
}

/// Draws without showing anything, to learn the height.
pub(super) fn measure(app: &App, ui: &mut Ui, with: &Recipient, entry: &Entry, width: f32) -> f32 {
    let place = Rect::from_min_size(ui.cursor().min, Vec2::new(width, 0.0));
    let builder = UiBuilder::new()
        .id_salt(("measure", entry.id()))
        .max_rect(place)
        .invisible();
    let mut child = ui.new_child(builder);
    draw(app, &mut child, with, entry, &mut None);
    child.min_rect().height()
}
