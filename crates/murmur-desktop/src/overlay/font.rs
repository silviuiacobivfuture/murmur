//! Text on the cards: how wide it is, where it breaks, and its outlines.

use skrifa::{
    FontRef, MetadataProvider,
    instance::{Location, Size},
    metrics::GlyphMetrics,
    outline::{DrawSettings, OutlinePen},
};
use tiny_skia::{Path, PathBuilder};

/// Size in points, and weight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Style {
    pub size: f32,
    pub weight: f32,
}

pub(super) struct Font(FontRef<'static>);

impl Font {
    /// `None` if this is no font.
    pub fn new(data: &'static [u8]) -> Option<Self> {
        FontRef::new(data).ok().map(Self)
    }

    fn location(&self, style: Style) -> Location {
        self.0.axes().location([("wght", style.weight)])
    }

    /// Whether each character has an outline. Without this, a box could show a text with
    /// holes in it, which may say something else.
    pub fn has_all(&self, text: &str) -> bool {
        let known = self.0.charmap();
        text.chars()
            .all(|c| c.is_whitespace() || known.map(c).is_some())
    }

    pub fn width(&self, text: &str, style: Style) -> f32 {
        let place = self.location(style);
        let sizes = self.0.glyph_metrics(Size::new(style.size), &place);
        text.chars().map(|c| self.advance(&sizes, c)).sum()
    }

    fn advance(&self, sizes: &GlyphMetrics<'_>, c: char) -> f32 {
        let glyph = self.0.charmap().map(c).unwrap_or_default();
        sizes.advance_width(glyph).unwrap_or(0.0)
    }

    /// The text, with its baseline at `y`.
    pub fn path(&self, text: &str, style: Style, x: f32, y: f32) -> Option<Path> {
        let place = self.location(style);
        let size = Size::new(style.size);
        let sizes = self.0.glyph_metrics(size, &place);
        let (known, outlines) = (self.0.charmap(), self.0.outline_glyphs());
        let mut pen = Pen {
            path: PathBuilder::new(),
            x,
            y,
        };
        for c in text.chars() {
            if let Some(outline) = outlines.get(known.map(c).unwrap_or_default()) {
                // One that cannot be read leaves its space empty.
                let _ = outline.draw(DrawSettings::unhinted(size, &place), &mut pen);
            }
            pen.x += self.advance(&sizes, c);
        }
        pen.path.finish()
    }

    /// Cut in the middle, so that a file keeps its ending.
    pub fn fit(&self, text: &str, style: Style, width: f32) -> String {
        if self.width(text, style) <= width {
            return text.to_owned();
        }
        let all: Vec<char> = text.chars().collect();
        let cut = |kept: usize| -> String {
            let head = kept.div_ceil(2);
            let tail = all.len() - (kept - head);
            let (head, tail) = (all.iter().take(head), all.iter().skip(tail));
            head.chain(['…'].iter()).chain(tail).collect()
        };
        let (mut fits, mut over) = (0, all.len());
        while over - fits > 1 {
            let middle = usize::midpoint(fits, over);
            match self.width(&cut(middle), style) <= width {
                true => fits = middle,
                false => over = middle,
            }
        }
        cut(fits)
    }

    /// Breaks the text into at most `most` lines. The last one shows that more follows.
    pub fn wrap(&self, text: &str, style: Style, width: f32, most: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let longer = match line.is_empty() {
                    true => word.to_owned(),
                    false => format!("{line} {word}"),
                };
                if self.width(&longer, style) <= width {
                    line = longer;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                line = self.fit(word, style, width);
            }
            if !line.is_empty() {
                lines.push(line);
            }
        }
        if lines.len() > most {
            lines.truncate(most);
            if let Some(last) = lines.last_mut() {
                let longer = format!("{last}…");
                *last = match self.width(&longer, style) <= width {
                    true => longer,
                    false => {
                        let mut short = last.clone();
                        while !short.is_empty() && self.width(&format!("{short}…"), style) > width
                        {
                            short.pop();
                        }
                        format!("{}…", short.trim_end())
                    }
                };
            }
        }
        lines
    }
}

struct Pen {
    path: PathBuilder,
    x: f32,
    y: f32,
}

/// Fonts count upwards, and pictures downwards.
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.y - y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.y - y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (left, base) = (self.x, self.y);
        self.path.quad_to(left + cx, base - cy, left + x, base - y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (left, base) = (self.x, self.y);
        let (a, b) = ((left + ax, base - ay), (left + bx, base - by));
        self.path.cubic_to(a.0, a.1, b.0, b.1, left + x, base - y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The one that the window has.
    pub const SANS: &[u8] = include_bytes!("../../../murmur-window/assets/AdwaitaSans-Regular.ttf");

    const TEXT: Style = Style {
        size: 13.0,
        weight: 400.0,
    };

    pub fn font() -> Font {
        Font::new(SANS).unwrap()
    }

    #[test]
    fn a_long_name_keeps_its_beginning_and_its_ending() {
        let font = font();
        let name = "a recording of the failing test on the other machine.webm";
        let short = font.fit(name, TEXT, 160.0);
        assert!(font.width(&short, TEXT) <= 160.0);
        assert!(
            short.starts_with("a rec") && short.ends_with(".webm"),
            "{short}"
        );
        assert_eq!(font.fit("a.txt", TEXT, 160.0), "a.txt");
        // Nothing fits, and it still ends.
        assert_eq!(font.fit(name, TEXT, 1.0), "…");
    }

    #[test]
    fn lines_are_never_wider_than_the_box() {
        let font = font();
        let text = "Not delivered yet. Click to answer it in murmur.\nRoom: home\n".repeat(4);
        let lines = font.wrap(&text, TEXT, 180.0, 5);
        assert_eq!(lines.len(), 5);
        assert!(lines.iter().all(|line| font.width(line, TEXT) <= 180.0));
        assert!(lines[4].ends_with('…'));
        assert_eq!(font.wrap("one\ntwo", TEXT, 180.0, 5), ["one", "two"]);
    }

    #[test]
    fn a_text_that_it_cannot_draw_is_known() {
        let font = font();
        assert!(font.has_all("Ștefan: “ok” – 48 MB/s\nнет"));
        assert!(!font.has_all("漢字"));
        assert!(font.path("48%", TEXT, 0.0, 0.0).is_some());
        assert!(font.path("  ", TEXT, 0.0, 0.0).is_none());
    }

    #[test]
    fn heavier_text_is_wider() {
        let heavy = Style {
            weight: 650.0,
            ..TEXT
        };
        let font = font();
        assert!(font.width("murmur", heavy) > font.width("murmur", TEXT));
    }
}
