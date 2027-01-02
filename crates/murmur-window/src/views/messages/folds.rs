//! Long exchanges between two agents, of which only the end is open. One line says how many
//! messages are folded away. What waits for the Human never is.

use eframe::egui::{
    Align2, CornerRadius, Rect, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2,
};
use murmur_core::Recipient;
use murmur_proto::EntryId;

use super::items::Items;
use crate::{
    app::App,
    icons, kit,
    text::{one_line, plural},
    theme::{self, Palette},
    threads::Entry,
    views::message_between::partner,
};

/// Fewer messages than this stay as they are.
const LEAST: usize = 5;
/// The last ones of an exchange stay open.
const OPEN: usize = 2;

struct Fold {
    from: usize,
    /// The first one that stays open.
    until: usize,
    ids: Vec<EntryId>,
    with: Recipient,
    steps: usize,
    is_open: bool,
}

#[derive(Default)]
pub struct Folds {
    all: Vec<Fold>,
    line: f32,
}

impl Folds {
    pub fn of(app: &App, with: &Recipient, entries: &[Entry], items: &Items) -> Self {
        let status = app.model.status.as_ref();
        let approvals = status.map_or(&[][..], |status| &status.approvals);
        let waits = |entry: &Entry| {
            let mut copies = entry.copies.iter();
            copies.any(|copy| approvals.iter().any(|item| item.id == copy.id))
        };
        let is_first = |id: Option<EntryId>, entry: &Entry| id == Some(entry.id());
        let fresh = app.talk.fresh.and_then(|(first, _)| first);
        let unread = app.unread(with).0;
        // From the first new message on, all of them stay.
        let end = entries.iter().position(|entry| {
            is_first(fresh, entry)
                || is_first(unread, entry)
                || entry.item.timestamp.millis > app.talk.opened
        });
        let end = end.unwrap_or(entries.len());
        let mut all = Vec::new();
        let mut from = 0;
        while from < end {
            let other = partner(app, with, &entries[from]);
            let Some(other) = other.filter(|_| !waits(&entries[from])) else {
                from += 1;
                continue;
            };
            let goes_on = |entry: &&Entry| {
                partner(app, with, entry).as_ref() == Some(&other) && !waits(entry)
            };
            let count = entries[from..end].iter().take_while(goes_on).count();
            if count >= LEAST {
                let until = from + count - OPEN;
                let ids: Vec<_> = entries[from..until].iter().map(Entry::id).collect();
                all.push(Fold {
                    from,
                    until,
                    with: other,
                    steps: items.steps(from, until - 1),
                    is_open: ids.iter().any(|id| app.talk.unfolded.contains(id)),
                    ids,
                });
            }
            from += count;
        }
        Self { all, line: 0.0 }
    }

    fn at(&self, index: usize) -> Option<&Fold> {
        let after = self.all.partition_point(|fold| fold.from <= index);
        let fold = self.all.get(after.checked_sub(1)?)?;
        (index < fold.until).then_some(fold)
    }

    /// Whether a message is folded away.
    pub fn hides(&self, index: usize) -> bool {
        self.at(index).is_some_and(|fold| !fold.is_open)
    }

    /// Whether also what stands above it is.
    pub fn hides_above(&self, index: usize) -> bool {
        let fold = self.at(index);
        fold.is_some_and(|fold| !fold.is_open && fold.from != index)
    }

    /// The line above a message that opens and closes an exchange.
    pub fn height(&self, index: usize) -> f32 {
        match self.at(index) {
            Some(fold) if fold.from == index => self.line.max(theme::CONTROL),
            _ => 0.0,
        }
    }

    /// Learns how high a line is that a finger can press.
    pub fn fit(&mut self, ui: &Ui) {
        self.line = theme::pressable(ui, theme::CONTROL);
    }

    /// Draws that line. Returns what is in it if it was pressed.
    pub fn draw(&self, app: &App, ui: &mut Ui, index: usize, place: Rect) -> Option<Vec<EntryId>> {
        let fold = self.at(index).filter(|fold| fold.from == index)?;
        let p = Palette::of(ui);
        let id = ui.scope_id().with(("fold", fold.ids.first()));
        let line = place.shrink2(Vec2::new(0.0, 2.0));
        let press = ui.interact(line, id, Sense::click());
        let count = plural(fold.ids.len() as u64, "earlier message", "earlier messages");
        let whose = one_line(&app.model.words_of(&fold.with), 60);
        let mut words = format!("{count} with {whose}");
        if fold.steps > 0 && !fold.is_open {
            words += &format!(", {}", plural(fold.steps as u64, "step", "steps"));
        }
        press.widget_info(|| WidgetInfo::selected(Role::Button, true, fold.is_open, &words));
        kit::marks::note(ui, id, line, false);
        let painter = ui.painter();
        let round = CornerRadius::same(theme::RADIUS);
        if press.hovered() {
            painter.add(Shape::rect_filled(line, round, p.raised));
        }
        let edge = Stroke::new(1.0, p.line);
        painter.rect_stroke(line, round, edge, eframe::egui::StrokeKind::Inside);
        let caret = if fold.is_open {
            icons::CARET_DOWN
        } else {
            icons::CARET_RIGHT
        };
        let mut left = line.left() + 12.0;
        for glyph in [caret, icons::ARROWS_LEFT_RIGHT] {
            let at = pos2(left, line.center().y);
            painter.text(
                at,
                Align2::LEFT_CENTER,
                glyph,
                theme::icon(theme::ICON_SMALL),
                p.soft,
            );
            left += theme::ICON_SMALL + 8.0;
        }
        let font = theme::regular(theme::SMALL);
        let most = (line.right() - left - 12.0).max(40.0);
        let words = kit::cut(ui, &words, &font, p.soft, most);
        let at = pos2(left, line.center().y - words.size().y / 2.0);
        ui.painter().galley(at, words, p.soft);
        kit::focus_ring(ui, &press, theme::RADIUS);
        press.clicked().then(|| fold.ids.clone())
    }
}

/// Opens an exchange, or folds it again.
pub fn turn(app: &mut App, ids: &[EntryId]) {
    let open = &mut app.talk.unfolded;
    if ids.iter().any(|id| open.contains(id)) {
        open.retain(|id| !ids.contains(id));
    } else {
        open.extend(ids.first());
    }
}
