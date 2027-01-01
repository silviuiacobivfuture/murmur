//! A file that is not sent yet, as large as there is room.

use std::{
    fs::File,
    path::{Path, PathBuf},
};

use eframe::egui::{FontId, Image, Label, RichText, ScrollArea, Ui, Vec2, load::SizedTexture};

use super::{Next, title};
use crate::{
    app::App,
    given::{Kind, MAX_READ, read_text},
    kit, text, theme,
};

pub struct Look {
    path: PathBuf,
    lines: Option<Vec<String>>,
    /// It was opened from the message without an address, which goes on.
    pub is_part_of_message: bool,
}

impl Look {
    pub fn new(path: PathBuf, is_part_of_message: bool) -> Self {
        Self {
            path,
            lines: None,
            is_part_of_message,
        }
    }

    pub fn show(&mut self, app: &App, ui: &mut Ui) -> Next {
        let name = self.path.file_name().unwrap_or_default();
        if title(ui, &text::one_line(&name.to_string_lossy(), 120)) {
            return Next::Close;
        }
        let Some(fact) = app.given.fact(ui.ctx(), &self.path) else {
            kit::loading(ui, "Looking at it");
            return Next::Stay;
        };
        let about = match fact.problem {
            Some(problem) => problem.words().into(),
            None => fact.about(),
        };
        kit::faint(ui, about);
        let space = Vec2::new(
            ui.available_width(),
            (ui.available_height() - 20.0).max(120.0),
        );
        match &fact.kind {
            Kind::Picture(Some(copies)) => {
                let shape = copies.large.resolution_vec2();
                let size = shape * (space / shape).min_elem().min(1.0);
                let picture = Image::from_texture(SizedTexture::new(copies.large.id(), size));
                let name = text::one_line(&name.to_string_lossy(), 80);
                let picture = picture.corner_radius(4).alt_text(format!("Picture {name}"));
                ui.vertical_centered(|ui| ui.add(picture.fit_to_exact_size(size)));
            }
            Kind::Text(_) => {
                let lines = self.lines.get_or_insert_with(|| read(&self.path));
                show_lines(ui, lines, space);
                if fact.size > MAX_READ {
                    kit::note(ui, "Only its start is shown here. All of it is sent.");
                }
            }
            Kind::Folder => {
                kit::note(ui, "The folder is packed and sent with everything in it.");
            }
            Kind::Picture(None) | Kind::Other => {
                kit::note(
                    ui,
                    "murmur cannot show this kind of file here. It can be sent.",
                );
            }
        }
        Next::Stay
    }
}

fn read(path: &Path) -> Vec<String> {
    let text = File::open(path)
        .ok()
        .and_then(|mut file| read_text(&mut file));
    let text = text.unwrap_or_default();
    text.lines().map(text::clean).collect()
}

fn show_lines(ui: &mut Ui, lines: &[String], space: Vec2) {
    let font = FontId::monospace(theme::SMALL);
    let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    let area = ScrollArea::both()
        .max_height(space.y)
        .auto_shrink([false, true]);
    area.show_rows(ui, height, lines.len(), |ui, rows| {
        for line in &lines[rows] {
            let line = RichText::new(line).font(font.clone());
            ui.add(Label::new(line).extend());
        }
    });
}
