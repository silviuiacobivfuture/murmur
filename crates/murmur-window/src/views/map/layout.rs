//! Where each agent of the map is, and the ways between them. The page has the same
//! numbers in `map/layout.js`. Every column has free space at its left and every row
//! above it, and the lines stay in there. So a line never goes through a name.

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

const GUTTER: f32 = 30.0;
const CELL_LEAST: f32 = 214.0;
const CELL_MOST: f32 = 360.0;
const CELL_HEIGHT: f32 = 52.0;
const ROW_GAP: f32 = 20.0;
const HEAD_HEIGHT: f32 = 48.0;
const HEAD_GAP: f32 = 14.0;
const ROUND: f32 = 7.0;

/// Where everything is, from the upper left corner of the map.
#[derive(Debug, Default)]
pub struct Placed {
    /// Of each machine, in its order.
    pub heads: Vec<Rect>,
    /// Of each machine, those of its cells.
    pub cells: Vec<Vec<Rect>>,
    pub height: f32,
}

/// Each number is how many cells a machine has. Machines stand beside each other as
/// long as there is room. With one column it is a list, and the lines are at its left.
pub fn place(counts: &[usize], width: f32) -> Placed {
    let columns = ((width / (CELL_LEAST + GUTTER)).floor() as usize).max(1);
    let is_list = columns == 1;
    let wide = match is_list {
        true => width,
        false => (width / columns as f32).min(CELL_MOST),
    };
    let row = CELL_HEIGHT + if is_list { 4.0 } else { ROW_GAP };
    let top = HEAD_HEIGHT + if is_list { 0.0 } else { HEAD_GAP };
    let mut placed = Placed::default();
    let (mut y, mut used, mut rows) = (0.0, 0, 0_usize);
    for &count in counts {
        let span = count.clamp(1, columns);
        if used > 0 && used + span > columns {
            y += top + rows as f32 * row + 12.0;
            (used, rows) = (0, 0);
        }
        let left = |column: usize| (used + column) as f32 * wide + GUTTER;
        let head = if count == 0 { span } else { 1 } as f32 * wide - GUTTER;
        let head = Rect::from_min_size(pos2(left(0), y), vec2(head, HEAD_HEIGHT));
        placed.heads.push(head);
        let cell = |index: usize| {
            let corner = pos2(left(index % span), y + top + (index / span) as f32 * row);
            Rect::from_min_size(corner, vec2(wide - GUTTER, CELL_HEIGHT))
        };
        placed.cells.push((0..count).map(cell).collect());
        used += span;
        rows = rows.max(count.div_ceil(span));
    }
    placed.height = y + top + rows as f32 * row;
    placed
}

/// The corners from one agent to another: to the free space at the left, along it to
/// the free space above the other one's row, and there across. `lane` keeps lines apart.
pub fn way(from: Rect, to: Rect, lane: usize) -> Vec<Pos2> {
    let side = |cell: Rect| cell.left() - 7.0 - (lane % 4) as f32 * 5.0;
    let (start, end) = (from.center().y, to.center().y);
    let first = [pos2(from.left() - 2.0, start), pos2(side(from), start)];
    let last = [pos2(side(to), end), pos2(to.left() - 3.0, end)];
    let above = to.top() - 4.0 - (lane % 3) as f32 * 5.0;
    let across = [pos2(side(from), above), pos2(side(to), above)];
    let across = match (from.left() - to.left()).abs() < 1.0 {
        true => &[][..],
        false => &across[..],
    };
    [&first[..], across, &last[..]].concat()
}

/// The same with round corners, as many short lines.
pub fn rounded(corners: &[Pos2]) -> Vec<Pos2> {
    const STEPS: usize = 6;
    let Some((first, last)) = corners.first().zip(corners.last()) else {
        return Vec::new();
    };
    let mut points = vec![*first];
    for part in corners.windows(3) {
        let [before, corner, after] = [part[0], part[1], part[2]];
        let (back, on) = (before - corner, after - corner);
        let round = ROUND.min(back.length() / 2.0).min(on.length() / 2.0);
        let (begins, ends) = (back.normalized() * round, on.normalized() * round);
        for step in 0..=STEPS {
            let share = step as f32 / STEPS as f32;
            let at = begins * (1.0 - share).powi(2) + ends * share.powi(2);
            points.push(corner + at);
        }
    }
    points.push(*last);
    points
}

/// The place on a line at this share of its length.
pub fn along(points: &[Pos2], share: f32) -> Option<Pos2> {
    let length = |part: &[Pos2]| (part[1] - part[0]).length();
    let mut left = points.windows(2).map(length).sum::<f32>() * share.clamp(0.0, 1.0);
    for part in points.windows(2) {
        let long = length(part);
        if left <= long && long > 0.0 {
            return Some(part[0] + (part[1] - part[0]) * (left / long));
        }
        left -= long;
    }
    points.last().copied()
}

/// The nearest one in a direction, for the arrow keys.
pub fn next(cells: &[Rect], from: Rect, to: Vec2) -> Option<usize> {
    let far = |cell: &Rect| {
        let way = cell.min - from.min;
        let along = way.dot(to);
        let aside = (way.x * to.y).abs() + (way.y * to.x).abs();
        (along > 1.0).then_some(along + aside * 3.0)
    };
    let all = cells.iter().enumerate();
    let all = all.filter_map(|(index, cell)| Some((index, far(cell)?)));
    all.min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_map_is_a_list_and_a_wide_one_has_machines_side_by_side() {
        let list = place(&[2, 1], 360.0);
        assert_eq!(list.cells[0][0].left(), list.cells[0][1].left());
        assert!(list.heads[1].top() > list.cells[0][1].bottom());
        let wide = place(&[2, 1], 1000.0);
        assert_eq!(wide.cells[0][0].top(), wide.cells[0][1].top());
        assert_eq!(wide.heads[0].top(), wide.heads[1].top());
        assert!(wide.heads[1].left() > wide.cells[0][1].right());
    }

    #[test]
    fn no_line_goes_through_an_agent_and_nothing_overlaps() {
        for width in [320.0, 700.0, 1000.0, 1300.0] {
            let map = place(&[7, 0, 3, 12, 1], width);
            let cells: Vec<_> = map.cells.concat();
            for (index, cell) in cells.iter().enumerate() {
                assert!(cell.right() <= width && cell.bottom() <= map.height);
                for other in &cells[index + 1..] {
                    assert!(!cell.shrink(1.0).intersects(*other), "at {width}");
                }
            }
            for (lane, from) in cells.iter().enumerate() {
                for to in cells.iter().filter(|to| *to != from) {
                    let way = way(*from, *to, lane);
                    for point in rounded(&way) {
                        let hit = cells.iter().find(|cell| cell.contains(point));
                        assert_eq!(hit, None, "at {width} from {from} to {to}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_arrows_go_to_the_nearest_agent() {
        let map = place(&[4], 520.0);
        let cells = &map.cells[0];
        assert_eq!(next(cells, cells[0], vec2(1.0, 0.0)), Some(1));
        assert_eq!(next(cells, cells[0], vec2(0.0, 1.0)), Some(2));
        assert_eq!(next(cells, cells[3], vec2(0.0, -1.0)), Some(1));
        assert_eq!(next(cells, cells[0], vec2(-1.0, 0.0)), None);
    }
}
