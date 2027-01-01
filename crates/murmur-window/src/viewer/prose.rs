//! Changes a text.

use eframe::egui::{
    Align, FontId, Frame, Id, Layout, Margin, ScrollArea, TextBuffer, TextEdit, TextFormat, Ui,
    UiBuilder, WidgetInfo, text::LayoutJob,
};

use super::{formatted::Formatted, history::Steps};
use crate::{
    app::App,
    text,
    theme::{self, Palette},
    views::painted::Goes,
};

/// Letters that come faster than this are one step for Undo, in seconds.
const ONE_STEP: f64 = 0.9;
/// All steps together, in bytes, so that a large text does not fill the memory.
const MOST_KEPT: usize = 40_000_000;

const PAD: f32 = 12.0;

pub struct Prose {
    steps: Steps<String>,
    text: String,
    /// When the last letter came.
    last: f64,
    is_code: bool,
    /// It has signs that nobody sees.
    pub hides: bool,
    /// The ends of the lines stay as they were.
    has_returns: bool,
    pub seen: Option<Formatted>,
    pub takes_keys: bool,
}

pub fn field() -> Id {
    Id::unique("viewer text")
}

impl Prose {
    pub fn new(source: &str, is_code: bool) -> Self {
        let text = text::clean(source);
        let most = (MOST_KEPT / (text.len() + 1000)).clamp(5, super::history::MOST_STEPS);
        Self {
            hides: text != source.replace('\r', ""),
            has_returns: source.contains("\r\n"),
            steps: Steps::new(text.clone(), most),
            text,
            last: f64::MIN,
            is_code,
            seen: None,
            takes_keys: true,
        }
    }

    pub fn is_changed(&self) -> bool {
        self.steps.is_changed()
    }

    pub fn can_undo(&self) -> bool {
        self.steps.can_undo()
    }

    pub fn step(&mut self, is_back: bool) {
        let is_done = match is_back {
            true => self.steps.undo(),
            false => self.steps.redo(),
        };
        if is_done {
            self.last = f64::MIN;
            self.text.clone_from(self.steps.now());
            if self.seen.is_some() {
                self.seen = Some(Formatted::new(&self.text));
            }
        }
    }

    /// Changes between the field and how it will look.
    pub fn preview(&mut self) {
        self.seen = match self.seen {
            Some(_) => None,
            None => Some(Formatted::new(&self.text)),
        };
        self.takes_keys = self.seen.is_none();
    }

    fn note(&mut self, now: f64) {
        self.steps
            .set(self.text.clone(), now - self.last < ONE_STEP);
        self.last = now;
    }

    pub fn made(&self) -> String {
        match self.has_returns {
            true => self.steps.now().replace('\n', "\r\n"),
            false => self.steps.now().clone(),
        }
    }

    pub fn show(&mut self, app: &App, ui: &mut Ui) -> Option<Goes> {
        if let Some(seen) = &mut self.seen {
            return seen.show(app, ui);
        }
        let p = Palette::of(ui);
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, p.page);
        let side = match theme::is_narrow(ui.ctx()) {
            true => 16.0,
            false if self.is_code => 24.0,
            false => ((all.width() - 812.0) / 2.0).max(24.0),
        };
        let (font, line) = match self.is_code {
            true => (FontId::monospace(theme::SMALL), theme::MONO_LINE),
            false => (theme::regular(theme::written(ui)), theme::LINE * 1.1),
        };
        let format = TextFormat {
            line_height: Some(line),
            ..TextFormat::simple(font, p.text)
        };
        let wraps = !self.is_code;
        let mut lay = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
            let mut job = LayoutJob::single_section(text.as_str().to_owned(), format.clone());
            job.wrap.max_width = if wraps { width } else { f32::INFINITY };
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let rows = ((all.height() - 2.0 * PAD) / line).floor().max(1.0) as usize;
        let text = &mut self.text;
        let takes_keys = std::mem::take(&mut self.takes_keys);
        let builder = UiBuilder::new()
            .max_rect(all)
            .layout(Layout::top_down(Align::Min));
        let response = ui
            .scope_builder(builder, |ui| {
                let area = ScrollArea::both().id_salt("text").auto_shrink(false);
                area.show(ui, |ui| {
                    let width = ui.available_width() - 2.0 * side;
                    ui.add_space(PAD);
                    let shown = ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side);
                        let edit = TextEdit::multiline(text)
                            .id(field())
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .desired_width(width)
                            .desired_rows(rows)
                            .layouter(&mut lay);
                        ui.add(edit)
                    });
                    ui.add_space(PAD);
                    shown.inner
                })
                .inner
            })
            .inner;
        ui.advance_cursor_after_rect(all);
        let role = eframe::egui::Role::MultilineTextInput;
        response.widget_info(|| WidgetInfo::labeled(role, true, "The text"));
        if takes_keys {
            response.request_focus();
        }
        if response.changed() {
            self.note(ui.input(|input| input.time));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(prose: &mut Prose, text: &str, now: f64) {
        prose.text = text.into();
        prose.note(now);
    }

    #[test]
    fn letters_that_come_fast_are_one_step() {
        let mut prose = Prose::new("a\r\nb", false);
        write(&mut prose, "a\nbc", 10.0);
        write(&mut prose, "a\nbcd", 10.3);
        write(&mut prose, "a\nbcd e", 15.0);
        assert_eq!(prose.made(), "a\r\nbcd e", "its lines end as before");
        prose.step(true);
        assert_eq!(prose.text, "a\nbcd");
        prose.step(true);
        assert!(!prose.is_changed() && !prose.can_undo());
        prose.step(false);
        assert_eq!(prose.text, "a\nbcd");
    }

    #[test]
    fn hidden_signs_are_told() {
        assert!(Prose::new("a\u{202e}b", false).hides);
        assert!(!Prose::new("a\r\nb\tc", false).hides);
        let mut prose = Prose::new("a\u{202e}b", false);
        write(&mut prose, "abc", 0.0);
        assert_eq!(prose.made(), "abc");
    }
}
