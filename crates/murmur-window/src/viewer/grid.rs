//! A table of any size: only the cells that can be seen are drawn. The first row has the
//! names of the columns and stays at the top, and the numbers stay at the left.

use std::{collections::HashSet, sync::Arc};

use eframe::egui::{
    Align2, FontId, Key, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use super::stage::{Manner, Stage};
use crate::{
    text,
    theme::{self, Palette},
};

const NARROWEST: f32 = 64.0;
const WIDEST: f32 = 320.0;
const NUMBER: f32 = 52.0;
const ROW: f32 = 34.0;
/// Rows that decide how wide a column is.
const MEASURED: usize = 300;

/// A change of one cell copies only its own row.
pub type Rows = Vec<Arc<Vec<String>>>;
/// Row and column.
pub type At = (usize, usize);

const MANNER: Manner = Manner {
    role: Role::Grid,
    ring: false,
    ..Manner::plain("Table. The arrow keys choose a cell")
};

pub struct Grid {
    pub stage: Stage,
    /// Where each column begins, and the end of the last.
    lefts: Vec<f32>,
    chosen: Option<At>,
    hits: HashSet<At>,
    reveals: bool,
}

pub fn cell(rows: &Rows, (row, column): At) -> &str {
    let row = rows.get(row);
    row.and_then(|row| row.get(column))
        .map_or("", String::as_str)
}

/// Such as: Row 3, “Price”
pub fn name_of(rows: &Rows, (row, column): At) -> String {
    let head = match row {
        0 => String::new(),
        _ => text::one_line(cell(rows, (0, column)), 30),
    };
    match head.as_str() {
        "" => format!("Row {}, column {}", row + 1, column + 1),
        head => format!("Row {}, “{head}”", row + 1),
    }
}

impl Grid {
    pub fn new(rows: &Rows) -> Self {
        let mut grid = Self {
            stage: Stage::new(),
            lefts: Vec::new(),
            chosen: None,
            hits: HashSet::new(),
            reveals: false,
        };
        grid.measure(rows);
        grid
    }

    /// The rows are others now.
    pub fn measure(&mut self, rows: &Rows) {
        let count = rows.iter().map(|row| row.len()).max().unwrap_or(0).max(1);
        let mut letters = vec![0; count];
        for row in rows.iter().take(MEASURED) {
            for (most, cell) in letters.iter_mut().zip(row.iter()) {
                *most = cell.chars().take(60).count().max(*most);
            }
        }
        let mut left = 0.0;
        self.lefts = vec![left];
        for letters in letters {
            left += (letters as f32 * 9.0 + 30.0).clamp(NARROWEST, WIDEST);
            self.lefts.push(left);
        }
        if let Some(at) = self.chosen {
            self.choose(rows, at);
        }
    }

    pub fn columns(&self) -> usize {
        self.lefts.len() - 1
    }

    pub fn chosen(&self) -> Option<At> {
        self.chosen
    }

    pub fn choose(&mut self, rows: &Rows, (row, column): At) {
        let last = |count: usize| count.saturating_sub(1);
        self.chosen = (!rows.is_empty())
            .then(|| (row.min(last(rows.len())), column.min(last(self.columns()))));
        self.reveals = true;
    }

    /// Chooses what was found there, and marks all others.
    pub fn mark(&mut self, hits: &[At]) {
        self.hits = hits.iter().copied().collect();
    }

    /// Moves the chosen cell. Returns whether the key does that.
    pub fn key(&mut self, rows: &Rows, key: Key) -> bool {
        let page = ((self.stage.room.y / ROW) as isize - 2).max(1);
        let many = self.columns() as isize;
        let (down, right) = match key {
            Key::ArrowDown => (1, 0),
            Key::ArrowUp => (-1, 0),
            Key::ArrowRight => (0, 1),
            Key::ArrowLeft => (0, -1),
            Key::PageDown => (page, 0),
            Key::PageUp => (-page, 0),
            Key::Home => (0, -many),
            Key::End => (0, many),
            _ => return false,
        };
        let to = match self.chosen {
            Some((row, column)) => (
                row.saturating_add_signed(down),
                column.saturating_add_signed(right),
            ),
            None => (1, 0),
        };
        self.choose(rows, to);
        true
    }

    fn reveal(&mut self, row_height: f32) {
        let Some((row, column)) = self.chosen.filter(|_| std::mem::take(&mut self.reveals)) else {
            return;
        };
        let (room, mut to) = (self.stage.room, self.stage.place());
        if row > 0 {
            let top = row as f32 * row_height;
            to.y = to.y.max(top + row_height - room.y).min(top - row_height);
        }
        to.x = to.x.max(NUMBER + self.lefts[column + 1] - room.x);
        to.x = to.x.min(self.lefts[column]);
        if to != self.stage.place() {
            self.stage.go_to(to, self.stage.inside);
        }
    }

    /// Returns whether another cell was chosen.
    pub fn show(&mut self, ui: &mut Ui, rows: &Rows) -> bool {
        let height = theme::pressable(ui, ROW);
        let size = vec2(
            NUMBER + self.lefts.last().copied().unwrap_or_default(),
            rows.len() as f32 * height,
        );
        self.stage.inside = size;
        self.stage.room = ui.available_size();
        self.reveal(height);
        let mut stage = std::mem::replace(&mut self.stage, Stage::new());
        // The cells have their names from it, which must stay the same.
        self.stage.id = stage.id;
        let pressed = stage.show(ui, MANNER, |ui, seen| {
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            self.cells(ui, rows, all, seen, height)
        });
        self.stage = stage;
        let Some(at) = pressed else {
            return false;
        };
        self.choose(rows, at);
        self.stage.takes_keys = true;
        ui.ctx().request_repaint();
        true
    }

    fn cells(&self, ui: &Ui, rows: &Rows, all: Rect, seen: Rect, height: f32) -> Option<At> {
        let p = Palette::of(ui);
        let columns = self.columns();
        let first = self.lefts.partition_point(|left| *left <= seen.left());
        let first = first.saturating_sub(1).min(columns - 1);
        let last = self.lefts.partition_point(|left| *left <= seen.right());
        let last = last.min(columns);
        let top = ((seen.top() / height) as usize).max(1);
        let end = ((seen.bottom() / height).ceil() as usize).min(rows.len());
        let corner = all.min + seen.min.to_vec2();
        let mut pressed = None;
        let mut line = |row: usize, y: f32| {
            let rect = Rect::from_min_size(pos2(corner.x, y), vec2(seen.width(), height));
            let fill = match row {
                0 => p.card,
                _ if row % 2 == 1 => p.page.lerp_to_gamma(p.card, 0.5),
                _ => p.page,
            };
            ui.painter().rect_filled(rect, 0.0, fill);
            for column in first..last {
                let left = all.left() + NUMBER + self.lefts[column];
                let width = self.lefts[column + 1] - self.lefts[column];
                let place = Rect::from_min_size(pos2(left, y), vec2(width, height));
                if self.one(ui, rows, (row, column), place, &p) {
                    pressed = Some((row, column));
                }
            }
            let number = Rect::from_min_size(rect.min, vec2(NUMBER, height));
            let fill = if row == 0 { p.card } else { p.page };
            ui.painter().rect_filled(number, 0.0, fill);
            ui.painter().text(
                number.right_center() - vec2(8.0, 0.0),
                Align2::RIGHT_CENTER,
                (row + 1).to_string(),
                theme::regular(theme::SMALL),
                p.faint,
            );
        };
        for row in top..end {
            line(row, all.top() + row as f32 * height);
        }
        // Above all others, so it is drawn last.
        if !rows.is_empty() {
            line(0, corner.y);
        }
        pressed
    }

    fn one(&self, ui: &Ui, rows: &Rows, at: At, place: Rect, p: &Palette) -> bool {
        let (is_chosen, words) = (self.chosen == Some(at), cell(rows, at));
        let response = ui.interact(place, self.stage.id.with(at), Sense::click());
        response.widget_info(|| {
            let words = text::one_line(words, 120);
            WidgetInfo::selected(Role::Cell, true, is_chosen, words)
        });
        if self.hits.contains(&at) {
            let fill = p.warn.gamma_multiply(0.3);
            ui.painter().rect_filled(place, 0.0, fill);
        }
        let font: FontId = match at.0 {
            0 => theme::medium(theme::BODY),
            _ => theme::regular(theme::BODY),
        };
        let mut job = LayoutJob::simple_singleline(text::one_line(words, 120), font, p.text);
        job.wrap = TextWrapping::truncate_at_width(place.width() - 24.0);
        let words = ui.painter().layout_job(job);
        let corner = pos2(place.left() + 12.0, place.center().y - words.size().y / 2.0);
        ui.painter().galley(corner, words, p.text);
        if is_chosen {
            let stroke = Stroke::new(2.0, p.accent);
            ui.painter()
                .rect_stroke(place, 0.0, stroke, StrokeKind::Inside);
        }
        response.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Rows {
        let row = |cells: &[&str]| Arc::new(cells.iter().map(|cell| (*cell).into()).collect());
        vec![
            row(&["Name", "Price"]),
            row(&["Tea"]),
            row(&["Milk", "2", "x"]),
        ]
    }

    #[test]
    fn a_cell_is_named_by_its_row_and_column() {
        let rows = rows();
        assert_eq!(name_of(&rows, (2, 1)), "Row 3, “Price”");
        assert_eq!(name_of(&rows, (0, 1)), "Row 1, column 2");
        assert_eq!(name_of(&rows, (2, 2)), "Row 3, column 3");
        assert_eq!(cell(&rows, (1, 1)), "");
    }

    #[test]
    fn the_keys_never_leave_the_table() {
        let rows = rows();
        let mut grid = Grid::new(&rows);
        assert!(grid.key(&rows, Key::ArrowUp));
        assert_eq!(
            grid.chosen(),
            Some((1, 0)),
            "the first press chooses a cell"
        );
        for (key, at) in [
            (Key::End, (1, 2)),
            (Key::ArrowRight, (1, 2)),
            (Key::PageDown, (2, 2)),
            (Key::Home, (2, 0)),
            (Key::PageUp, (1, 0)),
            (Key::ArrowUp, (0, 0)),
            (Key::ArrowUp, (0, 0)),
        ] {
            assert!(grid.key(&rows, key));
            assert_eq!(grid.chosen(), Some(at), "{key:?}");
        }
        assert!(!grid.key(&rows, Key::A));
    }
}
