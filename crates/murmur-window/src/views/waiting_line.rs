//! What waits, on one line above the views of a window that has no room for more.

use eframe::egui::{
    Align, Color32, CornerRadius, Id, Layout, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo,
};
use murmur_proto::{Event, InboxItem, Waiting};

use super::{
    dialogs,
    waiting::{is_answering, writer},
};
use crate::{
    app::{App, View},
    icons, kit, navigation, text,
    theme::{self, Palette, RADIUS},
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
    let warn = Palette::of(ui).warn;
    if row(ui, icons::BELL_RINGING, warn, &line, Some(&count)) {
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
        Waiting::Question { item } => match &item.event {
            Event::Question(question) => {
                let from = app.names_in(session).asker(item, &question.from);
                format!("{} asks you", app.title_in(session, &from))
            }
            _ => String::new(),
        },
        Waiting::Dialog { item } => match &item.event {
            Event::Dialog(dialog) => dialogs::title(app, session, item, dialog),
            _ => String::new(),
        },
        Waiting::Answer { .. } | Waiting::Role { .. } => String::new(),
    }
}

/// A notice that is pressed as a whole.
pub fn row(ui: &mut Ui, glyph: &str, color: Color32, line: &str, count: Option<&str>) -> bool {
    let p = Palette::of(ui);
    let size = Vec2::new(ui.available_width(), theme::pressable(ui, 40.0));
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, Id::unique(("notice line", glyph)), Sense::click());
    let name = match count {
        Some(count) => format!("{line}, {count} waiting"),
        None => line.to_owned(),
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let fill = match response.hovered() {
        true => p.card.lerp_to_gamma(color, 0.22),
        false => p.tint(color),
    };
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    let padding = if theme::is_small(ui) { 10.0 } else { 14.0 };
    let place = rect.shrink2(Vec2::new(padding, 0.0));
    let across = Layout::left_to_right(Align::Center);
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(place).layout(across));
    kit::icon_in(ui, glyph, theme::ICON_LIST, color);
    kit::right(ui, |ui| {
        if let Some(count) = count {
            navigation::counter(ui, count, p.side, color);
        }
        ui.with_layout(across, |ui| {
            let line = text::one_line(line, 300);
            kit::text(ui, line, theme::medium(theme::BODY), None);
        });
    });
    kit::focus_ring(ui, &response, RADIUS);
    response.clicked()
}
