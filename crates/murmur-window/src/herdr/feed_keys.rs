//! The keys that move the work of an agent.

use eframe::egui::{EventFilter, Id, Key, Ui};
use murmur_core::Address;

use crate::app::App;

/// How far the arrows scroll.
const STEP: f32 = 40.0;

/// With the focus on the work, the usual keys scroll it.
pub fn scroll_with_keys(app: &mut App, ui: &Ui, id: Id, who: &Address) {
    let filter = EventFilter {
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    let page = app.feed_height(who);
    for (key, by) in [
        (Key::ArrowDown, STEP),
        (Key::ArrowUp, -STEP),
        (Key::PageDown, page),
        (Key::Space, page),
        (Key::PageUp, -page),
        (Key::Home, -1e7),
        (Key::End, 1e7),
    ] {
        if app.overlay.is_none() && ui.input(|input| input.key_pressed(key)) {
            app.scroll_feed(who, by);
        }
    }
}
