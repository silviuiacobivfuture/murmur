//! The other rooms, each with a mark for every agent. A press shows it here, and an
//! agent can be dropped on it.

use eframe::egui::{Id, Pos2, Rect, Ui, UiBuilder, vec2};
use murmur_proto::RoomInfo;

use super::{
    facts::{self, WaitingAgents, told},
    paint::{cut, dot, write},
};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Row},
    moving, people,
    place::Spot,
    text::plural,
    theme::{self, Palette},
    views::all_rooms,
};

const MAX_MARKS: usize = 12;
/// The narrowest place of a room, and what is between two.
const LEAST: f32 = 280.0;
const BETWEEN: f32 = 24.0;
const MARK: f32 = 20.0;
const MARK_AFTER: f32 = 4.0;

pub fn others(app: &mut App, ui: &mut Ui, waiting: &WaitingAgents) {
    let all: Vec<_> = app
        .rooms()
        .iter()
        .filter(|room| !room.is_shown)
        .cloned()
        .collect();
    if all.is_empty() {
        return;
    }
    let title = if all.len() > 1 {
        "Other rooms"
    } else {
        "Other room"
    };
    kit::section_title(ui, title, |_| {});
    let width = ui.available_width();
    let columns = (((width + BETWEEN) / (LEAST + BETWEEN)).floor() as usize).max(1);
    let wide = (width - BETWEEN * (columns - 1) as f32) / columns as f32;
    let mut chosen = None;
    for line in all.chunks(columns) {
        let tiles: Vec<_> = line
            .iter()
            .map(|room| Tile::of(app, room, waiting))
            .collect();
        let tall = tiles
            .iter()
            .map(|tile| tile.height(wide))
            .fold(0.0, f32::max);
        let (_, area) = ui.allocate_space(vec2(width, tall));
        for (index, tile) in tiles.iter().enumerate() {
            let left = area.left() + index as f32 * (wide + BETWEEN);
            let place = Rect::from_min_size(Pos2::new(left, area.top()), vec2(wide, tall));
            let builder = UiBuilder::new().id_salt(&tile.room.id).max_rect(place);
            if ui
                .scope_builder(builder, |ui| tile.show(app, ui, place))
                .inner
            {
                chosen = Some(tile.room.id.clone());
            }
        }
    }
    ui.add_space(12.0);
    if let Some(room) = chosen {
        let spot = Spot {
            room,
            view: View::Home,
            who: None,
        };
        app.go_to(ui.ctx(), spot);
    }
}

struct Tile<'a> {
    room: &'a RoomInfo,
    mark: Option<String>,
    about: String,
    agents: Vec<facts::Is>,
}

impl<'a> Tile<'a> {
    fn of(app: &App, room: &'a RoomInfo, waiting: &WaitingAgents) -> Self {
        let agents = facts::members(room, waiting);
        let mut about = match &agents {
            Some(all) if all.is_empty() => vec!["No agent".into()],
            Some(all) => told(&facts::counts(all.iter().copied())),
            None => Vec::new(),
        };
        let agents = agents.unwrap_or_default();
        if room.waiting > 0 && !agents.contains(&facts::Is::Waits) {
            about.insert(0, format!("{} waiting for you", room.waiting));
        }
        let new = app.inbox.new_answers();
        let new = new.iter().filter(|entry| entry.room == room.id).count() as u64;
        if new > 0 {
            about.push(plural(new, "new answer", "new answers"));
        }
        if about.is_empty() {
            about.push(all_rooms::machines(room.machines, room.online));
        }
        Self {
            room,
            mark: people::mark(room),
            about: about.join(" · "),
            agents,
        }
    }

    /// How many marks fit beside each other.
    fn in_line(width: f32) -> usize {
        let left = width - theme::ICON_LIST - 12.0 - 24.0;
        ((left / (MARK + MARK_AFTER)).floor() as usize).max(1)
    }

    fn marks(&self) -> usize {
        self.agents.len().min(MAX_MARKS)
    }

    fn height(&self, width: f32) -> f32 {
        // The number after the marks takes the place of about two.
        let marks = self.marks() + if self.agents.len() > MAX_MARKS { 2 } else { 0 };
        let lines = marks.div_ceil(Self::in_line(width)) as f32;
        60.0 + if marks > 0 { 2.0 } else { 0.0 } + lines * (MARK + MARK_AFTER)
    }

    fn show(&self, app: &App, ui: &mut Ui, place: Rect) -> bool {
        let room = self.room;
        let online = all_rooms::machines(room.machines, room.online);
        let name = [
            Some(format!("Room {}", room.name)),
            self.mark.clone(),
            Some(self.about.clone()),
            Some(online.clone()),
        ];
        let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let line = Row {
            id: Id::unique(("map room", &room.id)),
            height: place.height(),
            selected: false,
            bleed: kit::PADDING,
            name: &name,
        };
        let reason = app.cannot_go(&room.id);
        let response = kit::row(ui, &line, |ui| {
            if reason.is_some() {
                ui.set_opacity(0.6);
            }
            self.paint(ui, place);
        });
        moving::room_shown(ui, place.expand2(vec2(kit::PADDING, 0.0)), &room.id);
        let is_pressed = response.clicked();
        kit::tip(response, reason.unwrap_or(&online));
        is_pressed && reason.is_none()
    }

    fn paint(&self, ui: &Ui, place: Rect) {
        let p = Palette::of(ui);
        let color = if self.mark.is_some() { p.guest } else { p.soft };
        let (left, top) = (place.left(), place.top() + 8.0);
        let glyph = |glyph, size, color| cut(ui, glyph, theme::icon(size), color, 30.0);
        let first = top + 11.0;
        let stack = glyph(icons::STACK, theme::ICON_LIST, color);
        write(ui, Pos2::new(left, first), stack);
        let caret = glyph(icons::CARET_RIGHT, theme::ICON, p.faint);
        write(ui, Pos2::new(place.right() - theme::ICON, first), caret);
        let x = left + theme::ICON_LIST + 12.0;
        let width = place.right() - 24.0 - x;
        let name = theme::medium(theme::BODY);
        let name = cut(ui, self.room.name.as_str(), name, p.text, width);
        let end = write(ui, Pos2::new(x, first), name);
        let small = theme::regular(theme::SMALL);
        if let Some(mark) = &self.mark {
            let mark = cut(ui, mark, small.clone(), p.guest, x + width - end - 8.0);
            write(ui, Pos2::new(end + 8.0, first), mark);
        }
        let about = cut(ui, &self.about, small.clone(), p.soft, width);
        write(ui, Pos2::new(x, top + 32.0), about);
        let in_line = Self::in_line(place.width());
        let at = |index: usize| {
            let (row, column) = (index / in_line, index % in_line);
            let by = vec2(column as f32, row as f32) * (MARK + MARK_AFTER);
            Pos2::new(x + MARK / 2.0, top + 46.0 + MARK / 2.0) + by
        };
        for (index, is) in self.agents.iter().take(MAX_MARKS).enumerate() {
            dot(ui, at(index), MARK, *is, is.icon(), 12.0);
        }
        if let Some(more) = self.agents.len().checked_sub(MAX_MARKS).filter(|m| *m > 0) {
            let more = cut(ui, &format!("+{more}"), small, p.soft, 40.0);
            write(ui, at(MAX_MARKS) - vec2(MARK / 2.0, 0.0), more);
        }
    }
}
