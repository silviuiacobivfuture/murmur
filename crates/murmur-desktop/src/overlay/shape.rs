//! The round corners of cards, where no compositor blends them.

use x11rb::protocol::xproto::Rectangle;

use super::sheet::RADIUS;
use crate::paint::Area;

/// The rows of a card with round corners, in pixels.
pub(super) fn round_rows((x, y, width, height): Area, scale: f32) -> Vec<Rectangle> {
    let (left, top) = ((x * scale).round() as i16, (y * scale).round() as i16);
    let (width, height) = ((width * scale) as u16, (height * scale) as u16);
    let radius = (RADIUS * scale).min(f32::from(height) / 2.0);
    let corner = radius.ceil() as u16;
    let inset = |row: u16| {
        let from = radius - f32::from(row) - 0.5;
        (radius - (radius * radius - from * from).max(0.0).sqrt()).round() as u16
    };
    let mut rows = vec![Rectangle {
        x: left,
        y: top + corner as i16,
        width,
        height: height.saturating_sub(2 * corner),
    }];
    for row in 0..corner.min(height / 2) {
        let inset = inset(row);
        for y in [row, height - 1 - row] {
            rows.push(Rectangle {
                x: left + inset as i16,
                y: top + y as i16,
                width: width.saturating_sub(2 * inset),
                height: 1,
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_round_and_inside_the_card() {
        let rows = round_rows((0.0, 10.0, 360.0, 100.0), 1.0);
        for row in &rows {
            assert!(row.x >= 0 && row.x as u16 + row.width <= 360);
            assert!(row.y >= 10 && row.y as u16 + row.height <= 110);
        }
        let first = rows.iter().min_by_key(|row| row.y).unwrap();
        assert!(first.x >= 7, "{}", first.x);
        // Each line of the card is there once.
        let lines: u16 = rows.iter().map(|row| row.height).sum();
        assert_eq!(lines, 100);
    }
}
