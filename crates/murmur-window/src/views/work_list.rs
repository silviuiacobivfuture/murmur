//! Shows lines of any height, of which only the visible ones are drawn. What is
//! being read stays where it is, whatever comes before or after it.

use std::{collections::HashMap, sync::Arc};

use eframe::egui::{Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2};
use murmur_core::Address;
use murmur_proto::Status;

use super::{
    work_entry::{Wish, draw, rail, space},
    work_lines::{Line, Lines, What},
};
use crate::{app::App, herdr::look, kit, theme};

const BETWEEN: f32 = 4.0;
/// Between what is inside something else.
const BETWEEN_PARTS: f32 = 6.0;
/// Below the last line that belongs to something.
const AFTER: f32 = 6.0;
/// More is loaded when the start is as near as this.
const NEAR: f32 = 240.0;
/// How far from the end still counts as there.
const END: f32 = 4.0;

/// What the lines were made from.
pub struct Sign {
    version: u64,
    /// Of the history, which has what was written to a subagent.
    history: u64,
    /// Kept, since another one could get its place in memory.
    status: Option<Arc<Status>>,
}

impl Sign {
    pub fn of(app: &App) -> Self {
        Self {
            version: app.work.version,
            history: match app.work.subagent {
                Some(_) => app.model.history.version,
                None => 0,
            },
            status: app.model.status.clone(),
        }
    }

    pub fn is_same(&self, other: &Self) -> bool {
        let place = |sign: &Self| sign.status.as_ref().map(Arc::as_ptr);
        (self.version, self.history) == (other.version, other.history)
            && place(self) == place(other)
    }
}

#[derive(Default)]
pub struct List {
    lines: Lines,
    sign: Option<Sign>,
    /// Measured heights, each with the stamp of its line.
    heights: HashMap<String, (u64, f32)>,
    width: f32,
    /// The height of everything and of what can be seen, and how far down that is.
    total: f32,
    view: f32,
    offset: f32,
    /// The visible lines in the last frame, and where they began.
    visible: Vec<(String, f32)>,
    /// The Human has moved away from the end.
    is_away: bool,
    /// Something was just opened, so what was pressed must stay where it is.
    is_held: bool,
    /// How far apart the lines are.
    between: f32,
    /// How far to scroll, as a key asked for.
    wanted: f32,
}

impl List {
    pub fn is_at_end(&self) -> bool {
        !self.is_away
    }

    pub fn hold(&mut self) {
        self.is_held = true;
    }

    pub fn go_to_end(&mut self) {
        self.is_away = false;
        self.total = 0.0;
    }

    pub fn view(&self) -> f32 {
        self.view
    }

    pub fn scroll_by(&mut self, by: f32) {
        self.wanted += by;
    }

    /// Those of a chat, which draws the lines itself.
    pub fn watch(&mut self, subagents: Vec<String>) {
        self.lines.subagents = subagents;
    }

    pub fn subagents(&self) -> &[String] {
        &self.lines.subagents
    }

    /// Where the lines begin, and how high all of them are together.
    fn places(&self) -> (Vec<f32>, f32) {
        let mut y = 0.0;
        let mut tops = Vec::with_capacity(self.lines.all.len());
        for (index, line) in self.lines.all.iter().enumerate() {
            tops.push(y);
            y += self.height(line) + self.gap(index);
        }
        (tops, y)
    }

    fn height(&self, line: &Line) -> f32 {
        self.heights
            .get(&line.key)
            .map_or(30.0, |(_, height)| *height)
    }

    fn gap(&self, index: usize) -> f32 {
        let depth = |index: usize| self.lines.all.get(index).map_or(0, |l| l.rails.len());
        match (depth(index), depth(index + 1)) {
            (here, next) if next < here => AFTER + self.between,
            (0, _) => self.between,
            _ => BETWEEN_PARTS,
        }
    }

    /// Where to scroll to, so that what was visible stays where it was.
    fn anchor(&self, tops: &[f32]) -> Option<f32> {
        let places: HashMap<_, _> = self
            .lines
            .all
            .iter()
            .map(|l| l.key.as_str())
            .zip(tops)
            .collect();
        let mut visible = self.visible.iter();
        let moved = visible.find_map(|(key, top)| Some(*places.get(key.as_str())? - top));
        moved.map(|moved| self.offset + moved)
    }
}

/// Returns whether the start is near and there is more before it.
pub fn show(
    app: &mut App,
    ui: &mut Ui,
    who: &Address,
    make: fn(&App, &Address) -> Lines,
    wish: &mut Option<Wish>,
) -> bool {
    let mut list = std::mem::take(&mut app.work.list);
    let is_near = scroll(&mut list, app, ui, who, make, wish);
    app.work.list = list;
    is_near
}

fn scroll(
    list: &mut List,
    app: &App,
    ui: &mut Ui,
    who: &Address,
    make: fn(&App, &Address) -> Lines,
    wish: &mut Option<Wish>,
) -> bool {
    list.between = look::between(ui, BETWEEN);
    let sign = Sign::of(app);
    let mut has_changed = !list.sign.as_ref().is_some_and(|known| known.is_same(&sign));
    if has_changed {
        list.sign = Some(sign);
        list.lines = make(app, who);
    }
    let width = (ui.available_width() - 6.0).max(0.0);
    if (list.width - width).abs() > 0.5 {
        list.width = width;
        list.heights.clear();
        has_changed = true;
    }
    if has_changed {
        measure(list, app, ui, who);
    }
    let (tops, total) = list.places();
    let view = ui.available_height();
    // With more lines than in the last frame, their end would count as too far.
    ui.spacing_mut().scroll.kinetic.rubber_band = false;
    let mut area = ScrollArea::vertical()
        .id_salt("work")
        .auto_shrink(false)
        .animated(false);
    let has_moved = (total - list.total).abs() > 0.5 || (view - list.view).abs() > 0.5;
    if has_changed || has_moved {
        let wanted = match list.is_away || list.is_held {
            true => list.anchor(&tops),
            false => Some(total - view),
        };
        let wanted = wanted
            .unwrap_or(list.offset)
            .clamp(0.0, (total - view).max(0.0));
        if (wanted - list.offset).abs() > 0.5 {
            area = area.vertical_scroll_offset(wanted);
        }
    }
    list.is_held = false;
    let by = std::mem::take(&mut list.wanted);
    if by != 0.0 {
        let most = (total - view).max(0.0);
        area = area.vertical_scroll_offset((list.offset + by).clamp(0.0, most));
    }

    let output = area.show_viewport(ui, |ui, viewport| {
        kit::marks::follow(ui);
        ui.set_height(total);
        ui.set_width(width);
        let origin = ui.max_rect().min;
        list.visible.clear();
        // The first one that ends below the start of what can be seen.
        let mut is_after = false;
        let first = tops.partition_point(|top| *top <= viewport.min.y);
        for (index, &top) in tops.iter().enumerate().skip(first.saturating_sub(2)) {
            // One more, where the keys can go.
            if top > viewport.max.y && is_after {
                break;
            }
            is_after = top > viewport.max.y;
            let line = &list.lines.all[index];
            let tall = list.height(line);
            let gap = list.gap(index);
            let area = Rect::from_min_size(pos2(origin.x, origin.y + top), Vec2::new(width, tall));
            let next = list.lines.all.get(index + 1);
            for (depth, is_subagent) in line.rails.iter().enumerate() {
                let goes_on = next.is_some_and(|next| next.rails.len() > depth);
                let more = if goes_on { gap } else { 0.0 };
                rail(ui, area, depth, more, *is_subagent);
            }
            let place = area.with_min_x(area.left() + space(ui, line.rails.len()));
            let builder = UiBuilder::new().max_rect(place);
            // Not by its place among the drawn ones, or the keys would lose it.
            let builder = builder.scope_id(ui.scope_id().with(&line.key));
            let drawn = ui.scope_builder(builder, |ui| draw(app, ui, who, line, wish));
            let actual = drawn.response.rect.height();
            if (actual - tall).abs() > 0.5 {
                list.heights.insert(line.key.clone(), (line.stamp, actual));
                ui.ctx().request_repaint();
            }
            // What was before all others stays there when more comes, so it does
            // not tell how far the rest has moved.
            let is_start = matches!(line.what, What::Earlier { .. } | What::EarlierTalks { .. });
            if !is_start && top + tall > viewport.min.y {
                list.visible.push((line.key.clone(), top));
            }
        }
    });
    list.offset = output.state.clamped_offset().y;
    list.is_away = list.offset < total - view - END;
    (list.total, list.view) = (total, view);
    list.lines.has_more && list.offset < NEAR
}

/// Draws new lines without showing anything, to learn their heights.
fn measure(list: &mut List, app: &App, ui: &mut Ui, who: &Address) {
    let one_line = look::fold_height(ui);
    // There the title of a line can take several.
    let is_small = theme::is_small(ui);
    let mut heights = HashMap::with_capacity(list.lines.all.len());
    for line in &list.lines.all {
        let known = list.heights.get(&line.key);
        let height = match (known, &line.what) {
            (Some((stamp, height)), _) if *stamp == line.stamp => *height,
            (_, What::Fold(_)) if !is_small => one_line,
            _ => {
                let width = list.width - space(ui, line.rails.len());
                let place = Rect::from_min_size(ui.cursor().min, Vec2::new(width, 0.0));
                let builder = UiBuilder::new()
                    .id_salt(("measure", &line.key))
                    .max_rect(place)
                    .invisible();
                let mut child = ui.new_child(builder);
                draw(app, &mut child, who, line, &mut None);
                child.min_rect().height()
            }
        };
        heights.insert(line.key.clone(), (line.stamp, height));
    }
    list.heights = heights;
}
