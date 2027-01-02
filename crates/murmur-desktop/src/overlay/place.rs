//! Where on a screen the cards go.

use murmur_proto::{ScreenPlace, Spot};

/// A screen, or the part of it that no bar takes. In pixels, or in points on macOS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The left top corner for cards of this size. `scale`: pixels in one point.
pub fn corner(place: ScreenPlace, size: (f32, f32), bounds: Bounds, scale: f32) -> (f32, f32) {
    let edge = f32::from(place.edge) * scale;
    let along = |cell: u8, start: f32, length: f32, size: f32| {
        // A far edge must not push them out on the other side.
        let free = (length - size).max(0.0);
        let edge = edge.min(free);
        start
            + match cell {
                0 => edge,
                1 => free / 2.0,
                _ => free - edge,
            }
    };
    let (column, row) = Spot::cell(place.spot);
    (
        along(column, bounds.x, bounds.width, size.0).round(),
        along(row, bounds.y, bounds.height, size.1).round(),
    )
}

#[cfg(test)]
mod tests {
    use murmur_proto::OnMonitor;

    use super::*;

    const SECOND: Bounds = Bounds {
        x: 1920.0,
        y: 200.0,
        width: 1280.0,
        height: 720.0,
    };

    fn at(spot: Spot, edge: u16) -> ScreenPlace {
        ScreenPlace {
            spot,
            monitor: OnMonitor::Pointer,
            edge,
        }
    }

    #[test]
    fn every_place_is_on_its_screen() {
        for spot in Spot::ALL {
            for edge in [0, 24, 400] {
                for size in [(360.0, 120.0), (720.0, 700.0), (2000.0, 2000.0)] {
                    let (x, y) = corner(at(spot, edge), size, SECOND, 2.0);
                    assert!(x >= SECOND.x && y >= SECOND.y, "{spot:?} {edge} {size:?}");
                    let fits = size.0 <= SECOND.width;
                    assert!(!fits || x + size.0 <= SECOND.x + SECOND.width);
                    assert!(!fits || y + size.1 <= SECOND.y + SECOND.height);
                }
            }
        }
    }

    #[test]
    fn the_edge_grows_with_the_scale() {
        let size = (360.0, 100.0);
        let place = at(Spot::BottomRight, 20);
        assert_eq!(corner(place, size, SECOND, 1.0), (2820.0, 800.0));
        assert_eq!(corner(place, size, SECOND, 2.0), (2800.0, 780.0));
        assert_eq!(
            corner(at(Spot::Top, 20), size, SECOND, 1.0),
            (2380.0, 220.0)
        );
    }
}
