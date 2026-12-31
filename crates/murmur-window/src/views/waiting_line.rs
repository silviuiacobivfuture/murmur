//! What waits, on one line above the views of a window that has no room for more.

use eframe::egui::{
    Align, Color32, CornerRadius, Id, Layout, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo,
};
use murmur_proto::{Event, InboxItem, Waiting};

use super::{
    changes, dialogs, tasks, updates,
    waiting::{is_answering, writer},
};
use crate::{
    app::{App, View},
    icons, kit, text,
    theme::{self, Palette, ROUND},
    threads,
};

/// The oldest of what waits, in any room.
pub fn show(app: &mut App, ui: &mut Ui) {
    let open = app.inbox.open();
    let is_open = |entry: &&InboxItem| match &entry.what {
        Waiting::Approval { item } => !is_answering(app, &entry.room, item),
        _ => true,
    };
    let open: Vec<_> = open.iter().filter(is_open).collect();
    let Some(first) = open.first() else {
        return;
    };
    let mut line = title(app, first);
    if app.rooms().len() > 1 {
        line = format!("{line} · {}", first.room_name);
    }
    let count = app.inbox.at_least(open.len());
    let p = Palette::of(ui);
    let (glyph, color) = match &first.what {
        Waiting::Versions { .. } => (icons::ARROWS_CLOCKWISE, p.update),
        _ => (icons::BELL_RINGING, p.warn),
    };
    if row(ui, glyph, color, &line, Some(&count)) {
        app.go(View::Home);
    }
}

/// What waits, in a few words.
pub fn title(app: &App, entry: &InboxItem) -> String {
    let room = &entry.room;
    match &entry.what {
        Waiting::Approval { item } => threads::message(item).map_or_else(String::new, |message| {
            let to = app.names_in(room).receiver(message);
            let from = writer(app, room, item, message);
            format!("Allow {from} to message {}?", app.words_in(room, &to))
        }),
        Waiting::Leaderless { agent, .. } => {
            let agent = app.words_in(room, agent);
            format!("The lead {agent} is away")
        }
        Waiting::Question { item } => match &item.event {
            Event::Question(question) => {
                let from = app.names_in(room).asker(item, &question.from);
                format!("{} asks you", app.words_in(room, &from))
            }
            _ => String::new(),
        },
        Waiting::Dialog { item } => match &item.event {
            Event::Dialog(dialog) => dialogs::title(app, room, item, dialog),
            _ => String::new(),
        },
        Waiting::Change { change } => changes::wisher_in(app, room, change),
        Waiting::Task { task, wish } => tasks::title(task, *wish),
        Waiting::Context { proposal } => match (&proposal.answer, &proposal.human) {
            (Some(_), _) => "Your proposal for a text has an answer".into(),
            (None, Some(human)) => format!("{human} proposes a text for one of your agents"),
            (None, None) => "One of your agents proposes a text".into(),
        },
        Waiting::Versions { versions } => updates::title(versions),
        Waiting::Update { notice } => format!("murmur {} is there", notice.release.version),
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
    let (fill, edge) = p.notice(color);
    let fill = if response.hovered() {
        p.tint(color)
    } else {
        fill
    };
    let edge = match color == p.takeover {
        true => Stroke::new(2.0, color),
        false => Stroke::new(1.0, edge),
    };
    let radius = CornerRadius::same(ROUND);
    let painter = ui.painter();
    painter.rect(rect, radius, fill, edge, StrokeKind::Inside);
    let padding = if theme::is_small(ui) { 10.0 } else { 14.0 };
    let place = rect.shrink2(Vec2::new(padding, 0.0));
    let across = Layout::left_to_right(Align::Center);
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(place).layout(across));
    kit::icon_in(ui, glyph, theme::ICON_LIST, color);
    kit::right(ui, |ui| {
        if let Some(count) = count {
            let word = if color == p.takeover { p.card } else { p.side };
            kit::count(ui, count, word, color);
        }
        ui.with_layout(across, |ui| {
            let line = text::one_line(line, 300);
            kit::text(ui, line, theme::medium(theme::BODY), None);
        });
    });
    kit::focus_ring(ui, &response, ROUND);
    response.clicked()
}
