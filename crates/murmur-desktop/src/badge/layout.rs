//! Sizes and positions, without drawing or talking to a display.

use super::{glyphs::GLYPHS, state::View};

pub(super) const HEIGHT: f32 = 28.0;
pub(super) const ICON: f32 = 18.0;
pub(super) const TEXT: f32 = 12.5;
/// Around the icon, which sits concentrically in the round end.
pub(super) const INSET: f32 = (HEIGHT - ICON) / 2.0;
const GAP: f32 = 7.0;
const END: f32 = 12.0;
const MAX_TITLE: usize = 22;

/// From the pointer's tip. Clears a normal cursor on both axes.
const OFFSET: (f32, f32) = (16.0, 20.0);
/// Kept free between the badge and the screen edge.
const MARGIN: i32 = 4;

/// Positions in unscaled pixels.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Layout {
    pub width: f32,
    pub title: String,
    pub title_x: f32,
    pub detail_x: f32,
}

pub(super) fn layout(view: &View) -> Layout {
    let title = shorten(&view.title);
    let title_x = INSET + ICON + GAP;
    let title_end = title_x + text_width(&title);
    if view.detail.is_empty() {
        return Layout {
            width: title_end + END,
            title,
            title_x,
            detail_x: title_end,
        };
    }
    let detail_x = title_end + GAP;
    // While a percentage counts up, the badge must not change its size.
    let detail_width = if view.progress.is_some() {
        text_width("00%")
    } else {
        text_width(&view.detail)
    };
    Layout {
        width: detail_x + detail_width + END,
        title,
        title_x,
        detail_x,
    }
}

fn shorten(title: &str) -> String {
    if title.chars().count() <= MAX_TITLE {
        return title.to_owned();
    }
    title.chars().take(MAX_TITLE - 1).chain(['…']).collect()
}

/// Characters without an outline are left out. Machine names never have any.
pub(super) fn glyph(c: char) -> Option<(f32, &'static str)> {
    GLYPHS
        .iter()
        .find(|(known, ..)| *known == c)
        .map(|(_, advance, outline)| (f32::from(*advance) / 1000.0, *outline))
}

pub(super) fn text_width(text: &str) -> f32 {
    let widths = text.chars().filter_map(glyph).map(|(advance, _)| advance);
    widths.sum::<f32>() * TEXT
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    fn distance(self, (x, y): (i32, i32)) -> i64 {
        let outside = |at: i32, start: i32, length: i32| {
            i64::from((start - at).max(at - (start + length - 1)).max(0))
        };
        outside(x, self.x, self.width) + outside(y, self.y, self.height)
    }
}

/// Where the badge's top left corner goes: below and right of the pointer, on
/// the pointer's monitor, switching sides where there is no room.
pub(super) fn place(
    pointer: (i32, i32),
    size: (i32, i32),
    monitors: &[Rect],
    scale: f32,
) -> (i32, i32) {
    let offset = (
        (OFFSET.0 * scale).round() as i32,
        (OFFSET.1 * scale).round() as i32,
    );
    // Between monitors of different sizes the pointer can be on none of them.
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.contains(pointer))
        .or_else(|| monitors.iter().min_by_key(|m| m.distance(pointer)));
    let Some(monitor) = monitor else {
        return (pointer.0 + offset.0, pointer.1 + offset.1);
    };
    let along = |at: i32, offset: i32, size: i32, start: i32, length: i32| {
        let last = start + length - size - MARGIN;
        let after = at + offset;
        let position = if after <= last {
            after
        } else {
            at - offset / 2 - size
        };
        // The start wins if the badge is larger than the monitor.
        position.min(last).max(start + MARGIN)
    };
    (
        along(pointer.0, offset.0, size.0, monitor.x, monitor.width),
        along(pointer.1, offset.1, size.1, monitor.y, monitor.height),
    )
}

/// The rows of a pill as (x, y, width), for servers that cannot blend windows.
pub(super) fn pill_rows(width: u16, height: u16) -> Vec<(u16, u16, u16)> {
    let radius = f32::from(height) / 2.0;
    (0..height)
        .map(|y| {
            let from_middle = f32::from(y) + 0.5 - radius;
            let half = (radius * radius - from_middle * from_middle)
                .max(0.0)
                .sqrt();
            let inset = (radius - half).round() as u16;
            (inset, y, width.saturating_sub(2 * inset))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::badge::state::Mark;

    const LEFT: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    const RIGHT: Rect = Rect {
        x: 1920,
        y: 200,
        width: 1280,
        height: 720,
    };
    const SIZE: (i32, i32) = (140, 28);

    fn view(title: &str, detail: &str, progress: Option<f32>) -> View {
        View {
            mark: Mark::Active,
            sending: true,
            receiving: false,
            title: title.into(),
            detail: detail.into(),
            progress,
        }
    }

    #[test]
    fn stays_inside_the_pointers_monitor_everywhere() {
        let monitors = [LEFT, RIGHT];
        for monitor in monitors {
            for x in (monitor.x..monitor.x + monitor.width).step_by(7) {
                for y in (monitor.y..monitor.y + monitor.height).step_by(7) {
                    for scale in [1.0, 2.0] {
                        let (left, top) = place((x, y), SIZE, &monitors, scale);
                        assert!(
                            left >= monitor.x
                                && top >= monitor.y
                                && left + SIZE.0 <= monitor.x + monitor.width
                                && top + SIZE.1 <= monitor.y + monitor.height,
                            "{x},{y} put it at {left},{top}"
                        );
                        let covers =
                            (left..left + SIZE.0).contains(&x) && (top..top + SIZE.1).contains(&y);
                        assert!(!covers, "{x},{y} is covered");
                    }
                }
            }
        }
    }

    #[test]
    fn follows_the_pointer_and_switches_sides() {
        assert_eq!(place((100, 100), SIZE, &[LEFT], 1.0), (116, 120));
        assert_eq!(place((1900, 1070), SIZE, &[LEFT], 1.0), (1752, 1032));
        // Next to the other monitor, not across the border.
        assert!(place((1919, 500), SIZE, &[LEFT, RIGHT], 1.0).0 < 1780);
    }

    #[test]
    fn copes_with_odd_screens() {
        assert_eq!(place((5, 5), SIZE, &[], 1.0), (21, 25));
        // In the dead area above the right monitor.
        let (x, y) = place((2200, 50), SIZE, &[LEFT, RIGHT], 1.0);
        assert!(x >= RIGHT.x && y >= RIGHT.y);
        let tiny = Rect {
            x: 0,
            y: 0,
            width: 50,
            height: 20,
        };
        assert_eq!(place((10, 10), SIZE, &[tiny], 1.0), (4, 4));
    }

    #[test]
    fn width_is_steady_while_progress_counts() {
        let width = |percent: &str| layout(&view("laptop", percent, Some(0.5))).width;
        assert_eq!(width("1%"), width("99%"));
    }

    #[test]
    fn long_names_are_cut() {
        let long = layout(&view(&"a".repeat(63), "", None));
        assert_eq!(long.title.chars().count(), MAX_TITLE);
        assert!(long.width < 260.0, "{}", long.width);
    }

    #[test]
    fn every_character_it_can_show_has_an_outline() {
        let words = "abcdefghijklmnopqrstuvwxyz0123456789-… machines items sent received done asks you failed %";
        assert!(words.chars().all(|c| glyph(c).is_some()));
    }

    #[test]
    fn pill_rows_are_round_and_symmetric() {
        let rows = pill_rows(140, 28);
        assert_eq!(rows.len(), 28);
        assert_eq!(rows[14], (0, 14, 140));
        assert!(rows[0].0 >= 8 && rows[0].0 == rows[27].0);
    }
}
