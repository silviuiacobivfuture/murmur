//! How much of a file is read and drawn. Nobody here chose the file.

use std::time::Duration;

/// A PDF or an office document that is larger is not opened.
pub const MAX_FILE: u64 = 32 * 1024 * 1024;
/// More of a text is cut off.
pub const MAX_TEXT: usize = 1024 * 1024;
/// Of a picture of a page, in pixels.
pub const MIN_WIDTH: u32 = 16;
pub const MAX_WIDTH: u32 = 4096;

pub(crate) const MAX_PIXELS: f64 = 40_000_000.0;
/// Of one side, as the drawing library counts.
pub(crate) const MAX_SIDE: f64 = 65_000.0;
pub(crate) const MAX_PAGES: usize = 5000;
pub(crate) const MAX_ROWS: usize = 5000;
pub(crate) const MAX_COLUMNS: usize = 500;
/// Of everything that is unpacked from one document.
pub(crate) const MAX_UNPACKED: u64 = 50 * 1024 * 1024;
pub(crate) const MAX_PARTS: usize = 10_000;
pub(crate) const MAX_DEPTH: usize = 256;
/// For one page, or for finding out what a file is.
pub(crate) const PATIENCE: Duration = Duration::from_secs(10);
/// Of what the other process says. Larger than any picture of a page.
pub(crate) const MAX_ANSWER: u64 = 200 * 1024 * 1024;
#[cfg(unix)]
pub(crate) const MAX_MEMORY: u64 = 2 * 1024 * 1024 * 1024;
