//! The commands that ran in the agent, in their places between the messages. Their
//! heights are known once they were drawn.

use std::collections::HashMap;

use eframe::egui::{Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2};
use murmur_core::Recipient;
use murmur_proto::CommandRun;

use crate::{app::App, threads::Entry, views::runs};

const BETWEEN: f32 = 8.0;
/// Until it was drawn.
const USUAL: f32 = 110.0;

#[derive(Default)]
pub struct Runs {
    all: Vec<CommandRun>,
    /// How many of them stand above each message. The rest stands at the end.
    above: Vec<usize>,
    heights: HashMap<String, f32>,
}

impl Runs {
    /// What ran before the messages that are loaded comes with those.
    pub fn place(&mut self, all: &[CommandRun], entries: &[Entry], has_older: bool) {
        let first = entries
            .first()
            .map_or(0, |entry| entry.item.timestamp.millis);
        let is_shown = |run: &&CommandRun| !has_older || run.at >= first;
        self.all = all.iter().filter(is_shown).cloned().collect();
        let mut count = 0;
        self.above = entries
            .iter()
            .map(|entry| {
                let at = entry.item.timestamp.millis;
                let before = count;
                count = self.all.partition_point(|run| run.at <= at).max(before);
                count - before
            })
            .collect();
    }

    fn from(&self, index: usize) -> usize {
        self.above.iter().take(index).sum()
    }

    fn above(&self, index: usize) -> &[CommandRun] {
        let from = self.from(index);
        let count = self.above.get(index).copied().unwrap_or(0);
        self.all.get(from..from + count).unwrap_or_default()
    }

    fn rest(&self) -> &[CommandRun] {
        self.all
            .get(self.from(self.above.len())..)
            .unwrap_or_default()
    }

    fn height_of(&self, runs: &[CommandRun]) -> f32 {
        let height = |run: &CommandRun| self.heights.get(&run.id).copied().unwrap_or(USUAL);
        runs.iter().map(|run| height(run) + BETWEEN).sum()
    }

    pub fn height(&self, index: usize) -> f32 {
        match self.all.is_empty() {
            true => 0.0,
            false => self.height_of(self.above(index)),
        }
    }

    pub fn forget_width(&mut self) {
        self.heights.clear();
    }

    /// Draws those above a message. `place` ends where that one begins.
    pub fn draw(&mut self, ui: &mut Ui, index: usize, place: Rect) -> Option<CommandRun> {
        let runs = self.above(index).to_vec();
        self.column(ui, &runs, place)
    }

    /// Draws those after the last message. Returns also how high they are.
    pub fn draw_rest(&mut self, ui: &mut Ui) -> Option<CommandRun> {
        let runs = self.rest().to_vec();
        let corner = ui.cursor().min;
        let size = Vec2::new(ui.available_width(), self.height_of(&runs));
        if runs.is_empty() {
            return None;
        }
        let again = self.column(ui, &runs, Rect::from_min_size(corner, size));
        ui.advance_cursor_after_rect(Rect::from_min_size(
            corner,
            Vec2::new(size.x, self.height_of(&runs)),
        ));
        again
    }

    fn column(&mut self, ui: &mut Ui, runs: &[CommandRun], place: Rect) -> Option<CommandRun> {
        let (mut top, mut again) = (place.top(), None);
        for run in runs {
            let known = self.heights.get(&run.id).copied();
            let size = Vec2::new(place.width(), known.unwrap_or(USUAL));
            let part = Rect::from_min_size(pos2(place.left(), top), size);
            let part = UiBuilder::new().id_salt(("run", &run.id)).max_rect(part);
            let drawn = ui.scope_builder(part, |ui| runs::draw(ui, run, true));
            if drawn.inner {
                again = Some(run.clone());
            }
            let actual = drawn.response.rect.height();
            if known.is_none_or(|known| (known - actual).abs() > 0.5) {
                self.heights.insert(run.id.clone(), actual);
                ui.ctx().request_repaint();
            }
            top += actual + BETWEEN;
        }
        again
    }
}

/// A chat without any message, in which a command ran.
pub(super) fn alone(app: &mut App, ui: &mut Ui, with: &Recipient, all: &[CommandRun]) {
    let mut again = None;
    ScrollArea::vertical()
        .id_salt(("runs", with))
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = BETWEEN;
            for run in all {
                if runs::draw(ui, run, true) {
                    again = Some(run.clone());
                }
            }
        });
    if let Some(run) = again {
        put_again(app, with, &run);
    }
}

/// Puts a command into the field, unless something is written there.
pub(super) fn put_again(app: &mut App, with: &Recipient, run: &CommandRun) {
    let draft = app.talk.drafts.entry(with.clone()).or_default();
    if !draft.is_empty() {
        let words = "There is a text in the field already";
        return app.notices.done(words.into(), None);
    }
    draft.text = runs::typed_of(run);
    app.talk.focus = true;
}
