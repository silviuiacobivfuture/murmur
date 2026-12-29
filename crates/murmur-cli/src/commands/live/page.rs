//! What the live view shows: the list, or one thing of it.

use murmur_proto::TaskWish;

use super::{Model, detail, places};
use crate::{
    commands::{
        messages::{Names, is_visible, preview, summary},
        overview::{self, Target, Waits},
        requests::Can,
    },
    look::{Look, Tone},
    text::{fit, width},
};

/// One thing that is looked at closely.
pub struct Open {
    pub at: Target,
    /// The first line that is shown.
    pub top: usize,
    /// How many are shown.
    pub shown: usize,
    /// Its end was on the screen.
    pub is_read: bool,
}

impl Open {
    pub fn new(at: Target) -> Self {
        Self {
            at,
            top: 0,
            shown: 0,
            is_read: false,
        }
    }
}

#[derive(Default)]
pub struct View {
    /// What is chosen in the list.
    pub at: Option<Target>,
    /// The first line of the list that is shown.
    top: usize,
    pub open: Option<Open>,
}

/// Any width will do to find out what there is.
fn plain() -> Look {
    Look {
        color: false,
        shades: false,
        width: Some(80),
        now: 0,
        zone: jiff::tz::TimeZone::UTC,
    }
}

impl View {
    /// Leaves what is gone, and chooses something if nothing is chosen.
    pub fn settle(&mut self, model: &Model) {
        let rows = overview::rows(&plain(), &model.status, true);
        let places = places(&rows);
        let is_there = |at: &Target| places.contains(&at);
        if self.open.as_ref().is_some_and(|open| !is_there(&open.at)) {
            self.open = None;
        }
        if !self.at.as_ref().is_some_and(is_there) {
            self.at = places.first().map(|at| (*at).clone());
        }
    }

    /// Chooses what is so many places further, at most the first or last.
    pub fn step(&mut self, model: &Model, by: isize) {
        let rows = overview::rows(&plain(), &model.status, true);
        let places = places(&rows);
        let now = places.iter().position(|at| Some(*at) == self.at.as_ref());
        let next = now.unwrap_or(0).saturating_add_signed(by);
        if let Some(last) = places.len().checked_sub(1) {
            self.at = Some(places[next.min(last)].clone());
        }
    }

    /// At most `height` lines.
    pub fn draw(&mut self, look: &Look, model: &Model, height: usize) -> Vec<String> {
        let columns = look.width.unwrap_or(80);
        let space = height.saturating_sub(3).max(1);
        let title = match &self.open {
            None => "murmur, live".to_owned(),
            Some(open) => format!("murmur, live › {}", detail::name(&open.at, model)),
        };
        let mut lines = vec![look.paint(Tone::Title, &fit(&title, columns))];
        let keys = match &mut self.open {
            Some(open) => {
                let body = detail::view(look, model, &open.at);
                let last = body.len().saturating_sub(space);
                open.top = open.top.min(last);
                open.shown = space;
                open.is_read |= open.top == last;
                let more = open.top < last;
                lines.extend(body.into_iter().skip(open.top).take(space));
                keys_for(model, &open.at, more)
            }
            None => {
                self.list(look, model, space, &mut lines);
                "↑ ↓ move   Enter opens and answers   q leaves".into()
            }
        };
        lines.truncate(space + 1);
        lines.resize(space + 2, String::new());
        lines.push(match (&model.problem, &model.done) {
            (Some(problem), _) => look.paint(Tone::Bad, &fit(&format!("✗ {problem}"), columns)),
            (None, Some(done)) => look.paint(Tone::Strong, &fit(done, columns)),
            (None, None) => look.paint(Tone::Quiet, &fit(&keys, columns)),
        });
        // Even a very low terminal keeps the keys in view.
        lines.split_off(lines.len().saturating_sub(height.max(1)))
    }

    fn list(&mut self, look: &Look, model: &Model, space: usize, lines: &mut Vec<String>) {
        if model.status.room.is_none() {
            lines.extend(look.hint(super::super::NO_ROOM).lines().map(Into::into));
            return;
        }
        let rows = overview::rows(look, &model.status, true);
        let chosen = rows
            .iter()
            .position(|row| row.at.is_some() && row.at == self.at)
            .unwrap_or(0);
        // The line below belongs to it as well. The first place shows the head.
        let is_first = !rows[..chosen].iter().any(|row| row.at.is_some());
        let first = if is_first { 0 } else { chosen };
        self.top = self.top.min(first).max((chosen + 3).saturating_sub(space));
        self.top = self.top.min(rows.len().saturating_sub(space)).min(chosen);
        let total = rows.len();
        for (index, row) in rows.into_iter().enumerate().skip(self.top).take(space) {
            lines.push(match index == chosen && row.at.is_some() {
                true => format!("{} {}", look.paint(Tone::Title, "›"), row.text),
                false => format!("  {}", row.text),
            });
        }
        if total + 3 <= space {
            recent(look, model, space - total - 2, lines);
        }
    }
}

/// The newest entries at the bottom, where there is room.
fn recent(look: &Look, model: &Model, free: usize, lines: &mut Vec<String>) {
    let names = Names::new(&model.status, &model.items);
    let items = model.items.iter().filter(|item| is_visible(item));
    let recent: Vec<_> = items.take(free).collect();
    if recent.is_empty() {
        return;
    }
    let columns = look.width.unwrap_or(80);
    lines.push(String::new());
    lines.push(format!("  {}", look.paint(Tone::Title, "Newest")));
    lines.extend(recent.into_iter().rev().map(|item| {
        let time = look.time(item.timestamp.millis);
        let state = names
            .state(item)
            .map_or(String::new(), |(_, word, _)| format!(" [{word}]"));
        let what = format!("{}{state}  {}", summary(&names, item), preview(&item.event));
        let what = fit(what.trim_end(), columns.saturating_sub(width(&time) + 4));
        format!("  {}  {what}", look.paint(Tone::Quiet, &time))
    }));
}

fn keys_for(model: &Model, at: &Target, more: bool) -> String {
    let answer = match model.waits(at) {
        None => "",
        Some(Waits::Role(request)) => match Can::of(request) {
            Can::Answer => "a accepts   d refuses   ",
            Can::Withdraw => "d withdraws it   ",
            Can::Wait => "",
        },
        Some(Waits::Task(_, TaskWish::Finish)) => "a finishes it   d gives it back   ",
        Some(Waits::Task(_, TaskWish::Refused)) => "a puts it away   ",
        Some(Waits::Task(_, TaskWish::Allow)) => "a allows   d cancels it   ",
        Some(waits) if waits.is_yes_or_no() => "a allows   d denies   ",
        Some(_) => "Enter answers   ",
    };
    let move_on = if more { "Space shows more   " } else { "" };
    format!("{answer}{move_on}Esc goes back")
}
