//! What waits, on one line above the views of a window that has no room for more.

use eframe::egui::{Align, CornerRadius, Id, Layout, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo};
use murmur_proto::{Ask, Event, InboxItem, Waiting};

use super::waiting::{is_answering, writer};
use crate::{
    app::{App, View},
    icons, kit, navigation, text,
    theme::{self, Palette, RADIUS, Tone},
    threads,
};

/// The oldest of what waits, in any session.
pub fn show(app: &mut App, ui: &mut Ui) {
    let open = app.inbox.open();
    let is_open = |entry: &&InboxItem| match &entry.what {
        Waiting::Approval { item } => !is_answering(app, &entry.session, item),
        _ => true,
    };
    let open: Vec<_> = open.iter().filter(is_open).collect();
    let Some(first) = open.first() else {
        return;
    };
    let mut line = title(app, first);
    if app.sessions().len() > 1 {
        line = format!("{line} · {}", first.session_name);
    }
    let count = app.inbox.at_least(open.len());
    if row(ui, &line, &count) {
        app.go(View::Home);
    }
    ui.add_space(theme::GAP);
}

/// What waits, in a few words.
pub fn title(app: &App, entry: &InboxItem) -> String {
    let session = &entry.session;
    match &entry.what {
        Waiting::Approval { item } => threads::message(item).map_or_else(String::new, |message| {
            let to = app.names_in(session).receiver(message);
            let from = writer(app, session, item, message);
            format!("Allow {from} to message {}?", app.title_in(session, &to))
        }),
        Waiting::Leaderless { agent, .. } => {
            let agent = app.title_in(session, agent);
            format!("The orchestrator {agent} is away")
        }
        Waiting::Question { item } | Waiting::Dialog { item } | Waiting::Answer { item } => {
            let (from, what) = match &item.event {
                Event::Question(question) => (&question.from, "asks you"),
                Event::Dialog(dialog) => match &dialog.ask {
                    Ask::Permission(_) => (&dialog.from, "asks for a permission"),
                    Ask::Questions(_) => (&dialog.from, "asks you a question"),
                },
                _ => return String::new(),
            };
            let from = app.names_in(session).asker(item, from);
            format!("{} {what}", app.title_in(session, &from))
        }
        Waiting::Role { .. } => String::new(),
    }
}

/// A notice that is pressed as a whole.
fn row(ui: &mut Ui, line: &str, count: &str) -> bool {
    let p = Palette::of(ui);
    let size = Vec2::new(ui.available_width(), theme::pressable(ui, 40.0));
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, Id::unique("waiting line"), Sense::click());
    let name = format!("{line}, {count} waiting");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let fill = match response.hovered() {
        true => p.card.lerp_to_gamma(p.warn, 0.22),
        false => p.wash(Tone::Warn),
    };
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    let padding = if theme::is_small(ui) { 10.0 } else { 14.0 };
    let place = rect.shrink2(Vec2::new(padding, 0.0));
    let across = Layout::left_to_right(Align::Center);
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(place).layout(across));
    kit::icon(ui, icons::BELL_RINGING, theme::ICON_LIST, Tone::Warn);
    kit::right(ui, |ui| {
        navigation::counter(ui, count, Tone::Warn);
        ui.with_layout(across, |ui| {
            let line = text::one_line(line, 300);
            kit::text(ui, line, theme::medium(theme::BODY), None);
        });
    });
    kit::focus_ring(ui, &response, RADIUS);
    response.clicked()
}
