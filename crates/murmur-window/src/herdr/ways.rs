//! The ways to the views in the sidebar, in the drawer of a small window and in an empty
//! pane. Which there are is told by the navigation of the window.

use eframe::egui::{Id, Rect, Ui, vec2};

use super::{
    actions::Act,
    look::{self, LINE},
    parts::{bit, row, rows, word_at, word_width, write, write_right},
    sidebar::{HEADING, heading},
};
use crate::{
    app::{App, View},
    navigation::Count,
    theme::Palette,
};

const VIEW: f32 = 22.0;

fn count(app: &App) -> usize {
    match app.herdr.spaces.has_views {
        true => View::TABS.len(),
        false => 0,
    }
}

/// Where the list begins in the lower part of the sidebar, of which the agents keep
/// more than half.
pub fn top(app: &App, place: Rect) -> f32 {
    let height = HEADING + VIEW * count(app) as f32;
    place.bottom() - height.min(place.height() * 0.4)
}

pub fn show(app: &mut App, ui: &mut Ui, place: Rect) {
    let all = (HEADING, VIEW, count(app));
    rows(
        ui,
        place,
        "herdr views",
        all,
        |ui, index, area| match index {
            None => views_heading(app, ui, area),
            Some(index) => view_row(app, ui, area, View::TABS[index]),
        },
    );
}

pub fn views_heading(app: &mut App, ui: &mut Ui, area: Rect) {
    heading(ui, area, "views");
    let has_views = app.herdr.spaces.has_views;
    let (word, name) = match has_views {
        true => ("hide", "Hide the views"),
        false => ("show", "Show the views"),
    };
    let key = area.with_min_x(area.right() - word_width(ui, word) - look::ch(ui));
    let key = key
        .with_max_x(key.right() - look::ch(ui))
        .with_max_y(key.top() + LINE);
    if word_at(ui, key, word, name, Palette::of(ui).faint).clicked() {
        app.herdr.spaces.has_views = !has_views;
    }
}

/// The way to a view, as the navigation of the window has it.
pub fn view_row(app: &mut App, ui: &mut Ui, area: Rect, view: View) {
    let is_now = app.has_view() && !app.types_beside() && app.view.tab() == view;
    let name = Count::of(app, view).label(view);
    let response = row(
        ui,
        area,
        Id::unique(("herdr way", view.name())),
        is_now,
        &name,
    );
    let line = area.shrink2(vec2(look::ch(ui), 0.0));
    let top = (area.height() - LINE) / 2.0;
    let line = line
        .with_min_y(area.top() + top)
        .with_max_y(area.top() + top + LINE);
    write_view(app, ui, line, view, is_now);
    if response.clicked() {
        app.herdr_act(Act::View(view));
    }
}

/// The name of a view, and how much it has for the Human.
pub fn write_view(app: &App, ui: &Ui, line: Rect, view: View, is_now: bool) {
    let p = Palette::of(ui);
    let count = Count::of(app, view);
    let mut wide = 0.0;
    if count.number > 0 {
        let color = if count.urgent {
            p.bad
        } else {
            look::extra(ui).teal
        };
        let text = format!("{} {}", count.number, count.what);
        wide = write_right(ui, line, &[bit(text, color)]);
    }
    let color = if is_now { p.text } else { p.soft };
    write(
        ui,
        line.with_max_x(line.right() - wide),
        &[bit(view.name(), color)],
    );
}
