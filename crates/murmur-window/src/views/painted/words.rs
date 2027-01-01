//! The words of a message, with its links, names and what was looked for.

use eframe::egui::WidgetInfo;

use super::*;
use crate::icons::without;

/// How large the sign of an agent is that is named.
const SIGN: f32 = 14.0;

/// How the words of a block look.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub(super) color: Color32,
    pub(super) size: f32,
    pub(super) is_bold: bool,
    pub(super) is_italic: bool,
}

impl Ink {
    pub(super) fn new(color: Color32, size: f32) -> Self {
        Self {
            color,
            size,
            is_bold: false,
            is_italic: false,
        }
    }

    pub(super) fn format(self, style: Style, p: &Palette) -> TextFormat {
        let font = match style {
            Style { code: true, .. } => FontId::monospace(self.size - 1.5),
            Style { bold: true, .. } => theme::bold(self.size),
            _ if self.is_bold => theme::bold(self.size),
            _ => theme::regular(self.size),
        };
        let mut format = plain(font, self.color);
        format.line_height = Some(theme::LINE.max(self.size * 1.4));
        format.italics = style.italic || self.is_italic;
        if style.struck {
            format.strikethrough = Stroke::new(1.0, self.color);
        }
        if style.code {
            format.background = p.text.gamma_multiply(0.09);
        }
        format
    }
}

/// A text of which some words lead somewhere.
pub(super) struct Painting<'a> {
    pub(super) job: LayoutJob,
    pub(super) letters: usize,
    pub(super) places: Vec<(Range<usize>, Goes)>,
    find: Sought<'a>,
    /// Behind what was found, behind the one that the Human is at, and on both.
    mark: [Color32; 3],
}

impl<'a> Painting<'a> {
    pub(super) fn new(find: Sought<'a>, p: &Palette) -> Self {
        Self {
            job: LayoutJob::default(),
            letters: 0,
            places: Vec::new(),
            find,
            mark: [p.warn, p.accent, p.page],
        }
    }

    /// Whether the Human is at the next place.
    fn is_now(&self) -> bool {
        let Some(before) = self.find.before else {
            return false;
        };
        let left = before.get();
        // All after it have a number that is never reached.
        before.set(left.checked_sub(1).unwrap_or(usize::MAX));
        left == 0
    }

    /// The sign before a name. It is no part of what is looked through or copied.
    fn sign(&mut self, sign: &str, format: TextFormat, goes: &Goes) {
        let from = self.letters;
        // A space that no line ends at keeps the name beside it.
        let sign = format!("{sign}\u{a0}");
        self.letters += sign.chars().count();
        self.places.push((from..self.letters, goes.clone()));
        self.job.append(&sign, 0.0, format);
    }

    pub(super) fn add(&mut self, words: &str, format: &TextFormat, goes: Option<Goes>) {
        let words = text::clean(words);
        let from = self.letters;
        self.letters += words.chars().count();
        if let Some(goes) = goes {
            self.places.push((from..self.letters, goes));
        }
        let mut rest = 0;
        for found in finds(&words, self.find.words) {
            self.job
                .append(&words[rest..found.start], 0.0, format.clone());
            let [usual, now, color] = self.mark;
            let marked = TextFormat {
                background: if self.is_now() { now } else { usual },
                color,
                ..format.clone()
            };
            self.job.append(&words[found.clone()], 0.0, marked);
            rest = found.end;
        }
        self.job.append(&words[rest..], 0.0, format.clone());
    }
}

/// Where `find`, which is in small letters, is in a text.
pub(super) fn finds(words: &str, find: &str) -> Vec<Range<usize>> {
    if find.is_empty() {
        return Vec::new();
    }
    let lower = words.to_lowercase();
    let found = lower.match_indices(find);
    // Some letters change their length, and then no place would fit.
    let fits = |range: &Range<usize>| {
        lower.len() == words.len()
            && words.is_char_boundary(range.start)
            && words.is_char_boundary(range.end)
    };
    let ranges = found.map(|(at, found)| at..at + found.len());
    ranges.filter(fits).collect()
}

pub(super) fn paint<'a>(
    app: &App,
    p: &Palette,
    spans: &[Span],
    ink: Ink,
    find: Sought<'a>,
) -> Painting<'a> {
    let mut painting = Painting::new(find, p);
    for span in spans {
        let format = ink.format(span.style, p);
        if let Some(to) = &span.to {
            let link = TextFormat {
                color: p.accent,
                underline: Stroke::new(1.0, p.accent),
                ..format.clone()
            };
            painting.add(&span.text, &link, Some(Goes::Web(to.clone())));
            if span.text != *to {
                // A name can say anything, so the machine is beside it.
                let color = p.faint;
                let beside = TextFormat { color, ..format };
                painting.add(&format!(" ({})", host(to)), &beside, None);
            }
            continue;
        }
        if span.style.code {
            painting.add(&span.text, &format, None);
            continue;
        }
        let mut rest = 0;
        for (at, goes) in named(app, &span.text) {
            painting.add(&span.text[rest..at.start], &format, None);
            let mut color = p.accent;
            if let Goes::Agent(who) = &goes {
                let whose = app.model.look_of(who, None).whose;
                color = whose.color(p);
                let sign = TextFormat {
                    font_id: theme::icon(SIGN),
                    color,
                    ..format.clone()
                };
                painting.sign(whose.icon(), sign, &goes);
            }
            let mention = TextFormat {
                color,
                ..format.clone()
            };
            painting.add(&span.text[at.clone()], &mention, Some(goes));
            rest = at.end;
        }
        painting.add(&span.text[rest..], &format, None);
    }
    painting
}

pub(super) fn words(
    app: &App,
    ui: &mut Ui,
    spans: &[Span],
    ink: Ink,
    find: Sought<'_>,
) -> Option<Goes> {
    let Painting { job, places, .. } = paint(app, &Palette::of(ui), spans, ink, find);
    let said = without(&job.text);
    let label = Label::new(job).wrap().selectable(true);
    let (corner, galley, response) = label.layout_in_ui(ui);
    if !ui.is_rect_visible(response.rect) {
        return None;
    }
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &said));
    let under = |at: Pos2| {
        let cursor = galley.cursor_from_pos(at - corner);
        let near = galley.pos_from_cursor(cursor).translate(corner.to_vec2());
        // Beside the end of a line there is no word.
        let is_on = near.expand(9.0).contains(at);
        let mut places = places.iter().filter(|_| is_on);
        places.find(|(range, _)| range.contains(&cursor.index.0))
    };
    let on = response.hover_pos().and_then(under).cloned();
    let color = ink.color;
    LabelSelectionState::label_text_selection(ui, &response, corner, galley, color, Stroke::NONE);
    let (_, goes) = on?;
    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    let is_clicked = response.clicked();
    response.on_hover_text(match &goes {
        Goes::Web(to) => to.clone(),
        Goes::Agent(who) => format!("Open {who}"),
        Goes::Task(key) => format!("Open the task {key}"),
    });
    is_clicked.then_some(goes)
}

/// Agents and tasks that this room knows, where they are named.
fn named(app: &App, text: &str) -> Vec<(Range<usize>, Goes)> {
    let is_of_name = |letter: char| letter.is_ascii_alphanumeric() || "@-#".contains(letter);
    let mut found = Vec::new();
    let mut rest = 0;
    while let Some(from) = text[rest..].find(is_of_name) {
        let from = rest + from;
        let end = text[from..].find(|letter| !is_of_name(letter));
        let end = end.map_or(text.len(), |end| from + end);
        rest = end;
        let word = text[from..end].trim_end_matches('-');
        let range = from..from + word.len();
        if word.contains('@') {
            if let Ok(who) = word.parse::<Address>()
                && app.model.agent(&who).is_some()
            {
                found.push((range, Goes::Agent(who)));
            }
        } else if word.contains('-') {
            let key = word.trim_start_matches('#');
            if app.tasks().iter().any(|task| task.key == key) {
                found.push((range, Goes::Task(key.to_owned())));
            }
        }
    }
    found
}
