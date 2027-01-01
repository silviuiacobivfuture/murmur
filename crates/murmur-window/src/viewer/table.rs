//! A table that is read, and one that is changed.

use std::sync::Arc;

use eframe::egui::{Id, Key, Label, RichText, ScrollArea, Ui};
use murmur_view::write_table;

use super::{
    grid::{At, Grid, Rows, cell, name_of},
    history::{MOST_STEPS, Steps},
    words::MOST_HITS,
};
use crate::{
    kit::{self, Button},
    text, theme,
};

pub struct Table {
    pub grid: Grid,
    pub rows: Rows,
    hits: Vec<At>,
}

impl Table {
    pub fn new(rows: Vec<Vec<String>>) -> Self {
        let rows: Rows = rows.into_iter().map(Arc::new).collect();
        Self {
            grid: Grid::new(&rows),
            rows,
            hits: Vec::new(),
        }
    }

    pub fn find(&mut self, words: &str) -> usize {
        let wanted = words.to_lowercase();
        self.hits.clear();
        if !wanted.is_empty() {
            let rows = self.rows.iter().enumerate();
            let cells = rows.flat_map(|(row, cells)| {
                let cells = cells.iter().enumerate();
                cells.map(move |(column, cell)| ((row, column), cell))
            });
            let found = cells.filter(|(_, cell)| cell.to_lowercase().contains(&wanted));
            self.hits = found.map(|(at, _)| at).take(MOST_HITS).collect();
        }
        self.grid.mark(&self.hits);
        self.hits.len()
    }

    pub fn go_to_hit(&mut self, number: usize) {
        if let Some(at) = self.hits.get(number) {
            self.grid.choose(&self.rows, *at);
        }
    }

    /// A cell shows its start. All of it is here.
    pub fn bar(&self, ui: &mut Ui) {
        let Some(at) = self.grid.chosen() else {
            return;
        };
        kit::faint(ui, name_of(&self.rows, at));
        let words = match text::clean(cell(&self.rows, at)) {
            words if words.is_empty() => "(empty)".into(),
            words => words,
        };
        let area = ScrollArea::vertical().id_salt("cell").max_height(64.0);
        area.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let words = RichText::new(words).font(theme::regular(theme::BODY));
            ui.add(Label::new(words).wrap().selectable(true));
        });
    }
}

pub struct TableEdit {
    pub grid: Grid,
    separator: char,
    steps: Steps<Rows>,
    /// What is in the field, and the cell that it is for.
    typed: (At, String),
    /// The cell that is written in now. All its letters are one step.
    writes: Option<At>,
    /// The field gets the keys as soon as it is drawn.
    takes_keys: bool,
}

pub fn field() -> Id {
    Id::unique("viewer cell")
}

impl TableEdit {
    pub fn new(rows: &Rows, separator: char, start: Option<At>) -> Self {
        let mut edit = Self {
            grid: Grid::new(rows),
            separator,
            steps: Steps::new(rows.clone(), MOST_STEPS),
            typed: ((0, 0), String::new()),
            writes: None,
            takes_keys: false,
        };
        edit.grid.stage.takes_keys = true;
        edit.choose(start.unwrap_or((1, 0)));
        edit
    }

    fn rows(&self) -> &Rows {
        self.steps.now()
    }

    fn choose(&mut self, at: At) {
        self.grid.choose(self.steps.now(), at);
        self.read();
    }

    /// The field gets what is in the cell.
    fn read(&mut self) {
        self.writes = None;
        if let Some(at) = self.grid.chosen() {
            self.typed = (at, text::clean(cell(self.rows(), at)));
        }
    }

    fn put(&mut self, rows: Rows, joins: bool) {
        self.steps.set(rows, joins);
        self.grid.measure(self.steps.now());
    }

    fn write(&mut self) {
        let ((row, column), words) = self.typed.clone();
        let mut rows = self.rows().clone();
        let Some(cells) = rows.get_mut(row).map(Arc::make_mut) else {
            return;
        };
        if cells.len() <= column {
            cells.resize(column + 1, String::new());
        }
        cells[column] = words;
        self.put(rows, self.writes == Some((row, column)));
        self.writes = Some((row, column));
    }

    fn add_row(&mut self) {
        let mut rows = self.rows().clone();
        let chosen = self.grid.chosen();
        let row = chosen.map_or(rows.len(), |(row, _)| row + 1);
        rows.insert(row, Arc::new(vec![String::new(); self.grid.columns()]));
        self.put(rows, false);
        self.choose((row, chosen.map_or(0, |(_, column)| column)));
    }

    fn add_column(&mut self) {
        let chosen = self.grid.chosen();
        let column = chosen.map_or(self.grid.columns(), |(_, column)| column + 1);
        let mut rows = self.rows().clone();
        for row in rows.iter_mut().map(Arc::make_mut) {
            row.resize(row.len().max(column), String::new());
            row.insert(column, String::new());
        }
        self.put(rows, false);
        self.choose((chosen.map_or(0, |(row, _)| row), column));
    }

    fn remove_row(&mut self, row: usize) {
        let mut rows = self.rows().clone();
        rows.remove(row);
        self.put(rows, false);
        self.grid.choose(self.steps.now(), (row, self.typed.0.1));
        self.read();
    }

    fn remove_column(&mut self, column: usize) {
        let mut rows = self.rows().clone();
        for row in rows.iter_mut().filter(|row| row.len() > column) {
            Arc::make_mut(row).remove(column);
        }
        self.put(rows, false);
        self.read();
    }

    pub fn is_changed(&self) -> bool {
        self.steps.is_changed()
    }

    pub fn can_undo(&self) -> bool {
        self.steps.can_undo()
    }

    pub fn step(&mut self, is_back: bool) {
        let is_done = match is_back {
            true => self.steps.undo(),
            false => self.steps.redo(),
        };
        if is_done {
            self.grid.measure(self.steps.now());
            self.read();
        }
    }

    /// Returns whether the key was used. `has_shift` writes a new line in the cell.
    pub fn key(&mut self, ui: &Ui, key: Key, has_shift: bool) -> bool {
        let is_field = ui.memory(|memory| memory.has_focus(field()));
        if key == Key::Enter && is_field && !has_shift {
            let (row, column) = self.typed.0;
            self.choose((row + 1, column));
            self.grid.stage.takes_keys = true;
            return true;
        }
        if !self.grid.stage.has_keys(ui) {
            return false;
        }
        if key == Key::Enter && self.grid.chosen().is_some() {
            self.takes_keys = true;
            return true;
        }
        let is_used = self.grid.key(self.steps.now(), key);
        if is_used {
            self.read();
        }
        is_used
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if self.grid.show(ui, self.steps.now()) {
            self.read();
        }
    }

    pub fn bar(&mut self, ui: &mut Ui) {
        let chosen = self.grid.chosen();
        if let Some(at) = chosen {
            kit::faint(ui, name_of(self.rows(), at));
            let area = ScrollArea::vertical().id_salt("cell text").max_height(96.0);
            let changed = area.show(ui, |ui| {
                // The ring is a little outside.
                let space = ui.available_rect_before_wrap().shrink2((2.0, 0.0).into());
                ui.add_space(2.0);
                let typed = &mut self.typed.1;
                let response = ui
                    .scope_builder(eframe::egui::UiBuilder::new().max_rect(space), |ui| {
                        ui.add_space(2.0);
                        kit::lines_field(ui, field(), "The text of the cell", typed, 1)
                    })
                    .inner;
                ui.add_space(2.0);
                if std::mem::take(&mut self.takes_keys) {
                    response.request_focus();
                }
                response.changed()
            });
            if changed.inner {
                self.write();
            }
        }
        let none = chosen.is_none().then_some("Choose a cell first");
        let only = (self.grid.columns() < 2).then_some("This is the only column");
        let is_narrow = theme::is_narrow(ui.ctx());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            self.row_tools(ui, chosen, none);
            if !is_narrow {
                self.column_tools(ui, chosen, none.or(only));
            }
        });
        if is_narrow {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                self.column_tools(ui, chosen, none.or(only));
            });
        }
    }

    fn row_tools(&mut self, ui: &mut Ui, chosen: Option<At>, none: Option<&str>) {
        if ui.add(Button::new("Add a row").small()).clicked() {
            self.add_row();
        }
        let button = Button::new("Remove the row").small().blocked(none);
        if ui.add(button).clicked()
            && let Some((row, _)) = chosen
        {
            self.remove_row(row);
        }
    }

    fn column_tools(&mut self, ui: &mut Ui, chosen: Option<At>, none: Option<&str>) {
        if ui.add(Button::new("Add a column").small()).clicked() {
            self.add_column();
        }
        let button = Button::new("Remove the column").small().blocked(none);
        if ui.add(button).clicked()
            && let Some((_, column)) = chosen
        {
            self.remove_column(column);
        }
    }

    pub fn made(&self) -> String {
        let rows: Vec<Vec<String>> = self.rows().iter().map(|row| row.to_vec()).collect();
        write_table(self.separator, &rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(rows: &[&[&str]]) -> TableEdit {
        let row = |row: &&[&str]| Arc::new(row.iter().map(|cell| (*cell).into()).collect());
        TableEdit::new(&rows.iter().map(row).collect(), ',', None)
    }

    fn write(edit: &mut TableEdit, words: &str) {
        edit.typed.1 = words.into();
        edit.write();
    }

    #[test]
    fn a_cell_is_written_in_one_step() {
        let mut edit = edit(&[&["a", "b"], &["1"]]);
        assert_eq!(edit.typed, ((1, 0), "1".into()));
        edit.choose((1, 1));
        write(&mut edit, "x");
        write(&mut edit, "x,y");
        assert_eq!(edit.made(), "a,b\n1,\"x,y\"\n");
        edit.step(true);
        assert!(!edit.is_changed(), "all letters of a cell go together");
        edit.step(false);
        assert_eq!(edit.typed.1, "x,y");
    }

    #[test]
    fn rows_and_columns_come_and_go() {
        let mut edit = edit(&[&["a", "b"], &["1"]]);
        edit.add_row();
        edit.add_column();
        assert_eq!(edit.grid.chosen(), Some((2, 1)));
        assert_eq!(edit.made(), "a,,b\n1,\n,,\n");
        edit.remove_column(1);
        edit.remove_row(2);
        assert_eq!(edit.made(), "a,b\n1\n");
        edit.remove_row(1);
        edit.remove_row(0);
        assert_eq!((edit.grid.chosen(), edit.made().as_str()), (None, ""));
        edit.add_row();
        assert_eq!(edit.grid.chosen(), Some((0, 0)));
    }

    #[test]
    fn what_is_looked_for_is_chosen() {
        let rows = vec![vec!["Name".into()], vec!["Tea".into(), "TEA".into()]];
        let mut table = Table::new(rows);
        assert_eq!(table.find("tea"), 2);
        table.go_to_hit(1);
        assert_eq!(table.grid.chosen(), Some((1, 1)));
        assert_eq!(table.find(""), 0);
    }
}
