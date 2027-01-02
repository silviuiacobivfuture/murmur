//! Where the keys of one line of the help stand, and its text.

use eframe::egui::Ui;

use crate::{kit, theme};

/// The height of one row of keys.
pub(super) const KEY_ROW: f32 = 28.0;
/// Text that is narrower than this is hard to read.
const LEAST_TEXT: f32 = 160.0;

/// How the keys of one line are laid out.
pub(super) struct Keys {
    /// Each combination has a row of its own, since they are too wide side by side.
    pub is_stacked: bool,
    pub tall: f32,
    /// Where the text begins. 0 if it stands below the keys.
    pub left: f32,
}

impl Keys {
    pub fn of(ui: &Ui, presses: &[String], column: f32, whole: f32) -> Self {
        let widths = presses.iter().map(|one| kit::keys_width(ui, one));
        let widths: Vec<_> = widths.collect();
        let gaps = theme::GAP * presses.len().saturating_sub(1) as f32;
        let side_by_side = widths.iter().sum::<f32>() + gaps;
        let is_stacked = presses.len() > 1 && side_by_side > column;
        let wide = match is_stacked {
            true => widths.iter().copied().fold(0.0, f32::max),
            false => side_by_side,
        };
        let rows = if is_stacked { presses.len() } else { 1 };
        let left = wide.max(column) + theme::GAP;
        Self {
            is_stacked,
            tall: KEY_ROW * rows as f32,
            left: if whole - left < LEAST_TEXT { 0.0 } else { left },
        }
    }

    pub fn is_above(&self) -> bool {
        self.left <= 0.0
    }
}
