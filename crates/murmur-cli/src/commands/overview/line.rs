//! One line of a view, which never gets wider than the terminal.

use crate::{
    look::{Look, Tone},
    text::{fit, width},
};

pub struct Line<'a> {
    look: &'a Look,
    space: usize,
    used: usize,
    text: String,
}

impl<'a> Line<'a> {
    pub fn new(look: &'a Look, space: usize) -> Self {
        Self {
            look,
            space,
            used: 0,
            text: String::new(),
        }
    }

    pub fn left(&self) -> usize {
        self.space - self.used
    }

    /// Adds as much of a text as fits.
    pub fn put(mut self, tone: Tone, text: &str) -> Self {
        let shown = fit(text, self.left());
        self.used += width(&shown);
        self.text += &self.look.paint(tone, &shown);
        self
    }

    /// Goes on at a column, at least one space further.
    pub fn to(mut self, column: usize) -> Self {
        let gap = column.saturating_sub(self.used);
        let gap = if self.used == 0 { gap } else { gap.max(1) };
        let gap = gap.min(self.left());
        self.text += &" ".repeat(gap);
        self.used += gap;
        self
    }

    /// Fills the rest.
    pub fn rule(self) -> Self {
        match self.left() {
            0..3 => self,
            left => self.put(Tone::Quiet, &format!("  {}", "─".repeat(left - 2))),
        }
    }

    pub fn end(self) -> String {
        self.text.trim_end().to_owned()
    }
}
