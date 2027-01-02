//! What the agent of a pane asks.

use eframe::egui::{Rect, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use murmur_core::Address;
use murmur_proto::{Event, InboxItem};

use super::View;
use crate::{
    app::App,
    herdr::{
        look::{self, LINE},
        parts::{bit, say},
    },
    inbox::key_of,
    theme::{self, Palette},
    views::{cards, dialogs, home},
};

impl View<'_> {
    /// What the agent asks, in the cards that are everywhere. They have a place
    /// of their own, so that news of the work never move the buttons. Returns
    /// how high they are.
    pub(super) fn asked(
        &self,
        app: &mut App,
        ui: &mut Ui,
        area: Rect,
        who: &Address,
        title: &str,
    ) -> f32 {
        if !self.is_first {
            return 0.0;
        }
        let space = app.space_id();
        let open: Vec<InboxItem> = app.waits_of(&space, who);
        // Twice the same buttons would get mixed up.
        if app.has_inbox_beside() {
            if open.is_empty() {
                return 0.0;
            }
            let line = area.shrink2(vec2(look::ch(ui), 0.0));
            let text = "It waits for you. Answer it in the Inbox beside this pane.";
            say(ui, line, &[bit(text, Palette::of(ui).bad)]);
            return theme::pressable(ui, LINE);
        }
        let all = std::mem::take(&mut app.talk.cards.ended);
        let (ended, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|ended| {
            matches!(&ended.item.event, Event::Dialog(dialog)
                if app.model.names.asker(&ended.item, &dialog.from) == *who)
        });
        let has_ended = !ended.is_empty();
        let mut height = 0.0;
        app.talk.cards.ended = ended;
        if has_ended || !open.is_empty() {
            let p = Palette::of(ui);
            let area = area.shrink2(vec2(look::ch(ui), 0.0));
            let line = area.with_max_y(area.top() + 1.0);
            ui.painter().rect_filled(line, 0.0, p.warn);
            let builder = UiBuilder::new()
                .id_salt("asked")
                .max_rect(area.with_min_y(line.max.y));
            let mut inner = ui.new_child(builder);
            inner.set_clip_rect(area.intersect(ui.clip_rect()));
            let shown = ScrollArea::vertical()
                .id_salt("asked")
                .auto_shrink([false, true])
                .show(&mut inner, |ui| {
                    ui.set_width((ui.available_width() - 6.0).max(0.0));
                    let is_steady = cards::is_steady(app);
                    let start = ui.cursor().min;
                    for (index, entry) in open.iter().enumerate() {
                        if index > 0 {
                            look::divider(ui);
                        }
                        ui.push_id(key_of(entry), |ui| home::card(app, ui, entry, false));
                    }
                    dialogs::ended(app, ui);
                    if !is_steady {
                        // It lies above the buttons and takes what is pressed.
                        let over = Rect::from_min_max(start, ui.min_rect().max);
                        let id = ui.scope_id().with("settling");
                        ui.interact(over, id, Sense::click_and_drag());
                    }
                });
            height = shown.content_size.y + 1.0;
            let name = format!("{title} waits for you");
            let id = ui.scope_id().with("asked name");
            let group = ui.interact(line, id, Sense::hover());
            group.widget_info(|| WidgetInfo::labeled(Role::Group, true, &name));
        }
        app.talk.cards.ended.extend(others);
        height
    }
}
