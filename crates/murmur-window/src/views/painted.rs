//! Shows a text with its formats. A link is a colour in the text and never hides
//! where it leads, and everything else stays the text that it is.

mod words;

use self::words::{Ink, Painting, paint, words};

use std::{cell::Cell, ops::Range, sync::Arc};

use eframe::egui::{
    self, Color32, FontFamily, FontId, Frame, Label, Margin, OpenUrl, Pos2, ScrollArea, Sense,
    Stroke, TextFormat, Ui, Vec2,
    cache::{ComputerMut, FrameCache},
    text::LayoutJob,
    text_selection::LabelSelectionState,
};
use murmur_core::Address;

use crate::{
    app::App,
    format::{self, Block, Span, Style},
    icons,
    kit::{self, Button},
    text,
    theme::{self, Palette},
};

/// Where a word in a text leads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Goes {
    Web(String),
    Agent(Address),
    /// By its key.
    Task(String),
}

/// What is looked for in a text, in small letters.
#[derive(Clone, Copy)]
pub struct Sought<'a> {
    pub words: &'a str,
    /// How many places come before the one that the Human is at.
    pub before: Option<&'a Cell<usize>>,
}

#[derive(Default)]
struct Reader;

impl ComputerMut<&str, Arc<[Block]>> for Reader {
    fn compute(&mut self, text: &str) -> Arc<[Block]> {
        format::read(text).into()
    }
}

/// The same text is not read in every frame.
type Known = FrameCache<Arc<[Block]>, Reader>;

pub fn blocks(ui: &Ui, text: &str) -> Arc<[Block]> {
    ui.memory_mut(|memory| memory.caches.cache::<Known>().get(text).clone())
}

/// All addresses on the web in a text, each once.
pub fn links(blocks: &[Block]) -> Vec<String> {
    let mut found = Vec::new();
    let mut note = |spans: &[Span]| {
        for to in spans.iter().filter_map(|span| span.to.as_ref()) {
            if !found.contains(to) {
                found.push(to.clone());
            }
        }
    };
    for block in blocks {
        match block {
            Block::Text(spans) | Block::Head(_, spans) | Block::Quote(spans) => note(spans),
            Block::Item { spans, .. } => note(spans),
            Block::Table(rows) => rows.iter().flatten().for_each(|cell| note(cell)),
            Block::Code { .. } | Block::Rule => {}
        }
    }
    found
}

/// The machine that an address leads to.
pub fn host(to: &str) -> &str {
    let rest = to.split_once("://").map_or(to, |(_, rest)| rest);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    &rest[..end]
}

/// Shows a text, with what is looked for marked in it. Returns where the Human
/// wants to go.
pub fn show(app: &App, ui: &mut Ui, text: &str, find: &str) -> Option<Goes> {
    let mut goes = None;
    let find = Sought {
        words: find,
        before: None,
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let blocks = blocks(ui, text);
        let mut was_item = false;
        for (index, block) in blocks.iter().enumerate() {
            let is_item = matches!(block, Block::Item { .. });
            if is_item && was_item {
                ui.add_space(-6.0);
            }
            was_item = is_item;
            ui.push_id(index, |ui| {
                if let Some(to) = one(app, ui, block, find) {
                    goes = Some(to);
                }
            });
        }
    });
    goes
}

/// Shows one part of a text.
pub fn one(app: &App, ui: &mut Ui, block: &Block, find: Sought<'_>) -> Option<Goes> {
    let p = Palette::of(ui);
    let body = theme::BODY;
    match block {
        Block::Text(spans) => words(app, ui, spans, Ink::new(p.text, body), find),
        Block::Head(_, spans) => {
            let ink = Ink {
                is_bold: true,
                ..Ink::new(p.text, theme::HEADING)
            };
            words(app, ui, spans, ink, find)
        }
        Block::Quote(spans) => kit::indented(ui, 14.0, |ui| {
            let ink = Ink {
                is_italic: true,
                ..Ink::new(p.soft, body)
            };
            words(app, ui, spans, ink, find)
        }),
        Block::Item { depth, mark, spans } => {
            kit::indented(ui, *depth as f32 * 18.0, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // The fonts have no such signs, but the icons have.
                    let (mark, font) = match mark.as_str() {
                        format::OPEN => (icons::SQUARE, theme::icon(theme::ICON)),
                        format::DONE => (icons::CHECK_SQUARE, theme::icon(theme::ICON)),
                        mark => (mark, theme::regular(body)),
                    };
                    let job = LayoutJob::single_section(mark.to_owned(), plain(font, p.soft));
                    let shown = ui.add(Label::new(job).selectable(false).extend());
                    // One below the other, however wide their marks are.
                    ui.add_space((14.0 - shown.rect.width()).max(0.0));
                    let down = egui::Layout::top_down(egui::Align::Min);
                    ui.with_layout(down, |ui| {
                        words(app, ui, spans, Ink::new(p.text, body), find)
                    })
                    .inner
                })
                .inner
            })
        }
        Block::Code { lang, text } => {
            code(ui, lang, text, find);
            None
        }
        Block::Table(rows) => table(app, ui, rows, find),
        Block::Rule => {
            let size = Vec2::new(ui.available_width(), 1.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, 0.0, p.line);
            None
        }
    }
}

fn plain(font: FontId, color: Color32) -> TextFormat {
    let line = match font.family {
        FontFamily::Monospace => theme::MONO_LINE,
        _ => theme::LINE.max(font.size * 1.4),
    };
    TextFormat {
        line_height: Some(line),
        ..TextFormat::simple(font, color)
    }
}

fn code(ui: &mut Ui, lang: &str, text: &str, find: Sought<'_>) {
    let p = Palette::of(ui);
    let margin = Margin {
        left: 14,
        right: 14,
        top: 2,
        bottom: 12,
    };
    // On the tone of one's own words the usual one would not be seen.
    let fill = p.text.gamma_multiply(0.06);
    let frame = Frame::new().fill(fill).corner_radius(theme::RADIUS);
    frame.inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        kit::small_controls(ui, |ui| {
            kit::faint(
                ui,
                match text::one_line(lang, 24) {
                    name if name.is_empty() => "Code".into(),
                    name => name,
                },
            );
            kit::right(ui, |ui| {
                let copy = Button::new("Copy").named("Copy the code").icon(icons::COPY);
                if ui.add(copy.small()).clicked() {
                    ui.ctx().copy_text(text::clean(text));
                }
            });
        });
        ScrollArea::horizontal()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let format = plain(FontId::monospace(theme::SMALL), p.text);
                let mut painting = Painting::new(find, &p);
                painting.add(text, &format, None);
                ui.add(Label::new(painting.job).extend().selectable(true));
            });
    });
}

fn table(app: &App, ui: &mut Ui, rows: &[Vec<Vec<Span>>], find: Sought<'_>) -> Option<Goes> {
    let p = Palette::of(ui);
    let mut goes = None;
    let widest = ui.available_width() * 0.6;
    ScrollArea::horizontal()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let grid = egui::Grid::new("table").spacing([20.0, 8.0]);
            grid.max_col_width(widest).show(ui, |ui| {
                for (index, row) in rows.iter().enumerate() {
                    let ink = match index {
                        0 => Ink::new(p.faint, theme::SMALL),
                        _ => Ink::new(p.text, theme::BODY),
                    };
                    for (column, cell) in row.iter().enumerate() {
                        ui.push_id((index, column), |ui| {
                            goes = words(app, ui, cell, ink, find).or(goes.take());
                        });
                    }
                    ui.end_row();
                }
            });
        });
    goes
}

/// In how many places of a part something is, as `one` marks them.
pub fn places_in(app: &App, ui: &Ui, block: &Block, find: &str) -> usize {
    const MANY: usize = usize::MAX / 2;
    let p = Palette::of(ui);
    let left = Cell::new(MANY);
    let find = Sought {
        words: find,
        before: Some(&left),
    };
    let count = |spans: &[Span]| {
        paint(app, &p, spans, Ink::new(p.text, theme::BODY), find);
    };
    match block {
        Block::Text(spans) | Block::Head(_, spans) | Block::Quote(spans) => count(spans),
        Block::Item { spans, .. } => count(spans),
        Block::Table(rows) => rows.iter().flatten().for_each(|cell| count(cell)),
        Block::Code { text, .. } => {
            let format = plain(FontId::monospace(theme::SMALL), p.text);
            Painting::new(find, &p).add(text, &format, None);
        }
        Block::Rule => {}
    }
    MANY - left.get()
}

/// Goes where a word leads.
pub fn go(app: &mut App, ui: &Ui, goes: Goes) {
    match goes {
        Goes::Web(to) => ui.ctx().open_url(OpenUrl::new_tab(to)),
        Goes::Agent(who) => app.open_agent(who),
        Goes::Task(key) => {
            let room = app.here();
            app.open_task(ui.ctx(), &room, &key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{words::finds, *};

    #[test]
    fn a_link_names_the_machine_that_it_leads_to() {
        assert_eq!(
            host("https://murmur.example:8080/a?b"),
            "murmur.example:8080"
        );
        assert_eq!(host("http://murmur.example"), "murmur.example");
        let read =
            format::read("[a](https://one.example/x) https://one.example/x\n- https://b.example");
        assert_eq!(links(&read), ["https://one.example/x", "https://b.example"]);
    }

    #[test]
    fn what_is_looked_for_is_found_in_any_case() {
        assert_eq!(finds("The Price and the price", "price"), [4..9, 18..23]);
        assert!(finds("abc", "").is_empty());
        // The small form of this letter is longer.
        assert!(finds("İ price", "price").is_empty());
    }
}
