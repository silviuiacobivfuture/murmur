//! Markdown with its formats, as in messages.

use std::{cell::Cell, sync::Arc};

use eframe::egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, vec2};

use super::{
    stage::{Manner, Stage},
    tall::Tall,
    words::MOST_HITS,
};
use crate::{
    app::App,
    format::{self, Block, Span},
    text, theme,
    views::painted::{self, Goes, Sought},
};

pub struct Formatted {
    pub stage: Stage,
    blocks: Arc<[Block]>,
    /// In small letters.
    words: String,
    /// The part that each place is in, and how many are before it there.
    hits: Vec<(usize, usize)>,
    now: usize,
    tall: Option<(f32, Tall)>,
    seeks: bool,
}

/// About how high a part is.
fn guess(block: &Block, width: f32) -> f32 {
    let letters = |spans: &[Span]| -> usize { spans.iter().map(|span| span.text.len()).sum() };
    let rows = |letters: usize| (letters as f32 * 7.0 / width).ceil().max(1.0) * theme::LINE;
    match block {
        Block::Text(spans) | Block::Head(_, spans) | Block::Quote(spans) => rows(letters(spans)),
        Block::Item { spans, .. } => rows(letters(spans)),
        Block::Table(lines) => lines.len() as f32 * 30.0,
        Block::Code { text, .. } => text.split('\n').count() as f32 * theme::MONO_LINE + 48.0,
        Block::Rule => 1.0,
    }
}

/// The space before a part.
fn gap(blocks: &[Block], index: usize) -> f32 {
    let is_item = |index: usize| matches!(blocks.get(index), Some(Block::Item { .. }));
    match index {
        0 => 0.0,
        _ if is_item(index) && is_item(index - 1) => 4.0,
        _ => 10.0,
    }
}

impl Formatted {
    pub fn new(source: &str) -> Self {
        Self {
            stage: Stage::new(),
            blocks: format::read(&text::clean(source)).into(),
            words: String::new(),
            hits: Vec::new(),
            now: 0,
            tall: None,
            seeks: false,
        }
    }

    pub fn find(&mut self, app: &App, ui: &Ui, words: &str) -> usize {
        self.words = words.to_lowercase();
        self.hits.clear();
        if self.words.is_empty() {
            return 0;
        }
        for (index, block) in self.blocks.iter().enumerate() {
            let count = painted::places_in(app, ui, block, &self.words);
            self.hits.extend((0..count).map(|before| (index, before)));
            if self.hits.len() >= MOST_HITS {
                break;
            }
        }
        self.hits.len()
    }

    pub fn go_to_hit(&mut self, number: usize) {
        (self.now, self.seeks) = (number, true);
    }

    pub fn show(&mut self, app: &App, ui: &mut Ui) -> Option<Goes> {
        let pad = if theme::is_narrow(ui.ctx()) {
            16.0
        } else {
            24.0
        };
        let room = ui.available_width();
        let width = room.min(theme::WIDEST) - 2.0 * pad;
        let blocks = self.blocks.clone();
        if self.tall.as_ref().is_none_or(|(known, _)| *known != width) {
            let heights = blocks.iter().enumerate();
            let heights = heights.map(|(index, block)| gap(&blocks, index) + guess(block, width));
            self.tall = Some((width, Tall::new(heights.collect())));
        }
        let (_, mut tall) = self.tall.take()?;
        let size = vec2(room, tall.height() + 2.0 * pad);
        let now = self.hits.get(self.now).copied();
        if let Some((block, _)) = now.filter(|_| self.seeks) {
            let top = pad + tall.top(block);
            let part = Rect::from_min_size(
                (0.0, top).into(),
                vec2(1.0, tall.top(block + 1) + pad - top),
            );
            self.stage.inside.y = self.stage.inside.y.max(size.y);
            self.stage.reveal(part);
        }
        self.seeks = false;
        let words = self.words.as_str();
        let (goes, seen) = self.stage.show(ui, Manner::plain("Text"), |ui, seen| {
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            let (mut goes, mut known) = (None, Vec::new());
            for index in tall.between(seen.top() - pad, seen.bottom() - pad) {
                let gap = gap(&blocks, index);
                let top = pad + tall.top(index) + gap;
                let at = all.min + vec2((room - width) / 2.0, top);
                let space = Rect::from_min_size(at, vec2(width, 1e6));
                let builder = UiBuilder::new().id_salt(index).max_rect(space);
                let before = now.filter(|(of, _)| *of == index).map(|(_, before)| before);
                let before = Cell::new(before.unwrap_or(usize::MAX));
                let find = Sought {
                    words,
                    before: Some(&before),
                };
                let down = Layout::top_down(Align::Min);
                let mut inside = ui.new_child(builder.layout(down));
                inside.spacing_mut().item_spacing.y = 10.0;
                goes = painted::one(app, &mut inside, &blocks[index], find).or(goes);
                known.push((index, inside.min_rect().height() + gap));
            }
            (goes, known)
        });
        if tall.learn(&seen) {
            ui.ctx().request_repaint();
        }
        self.tall = Some((width, tall));
        goes
    }
}
