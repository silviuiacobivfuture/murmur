//! Changes a file. What is made is always a new one.

use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
};

use eframe::egui::{Context, Key, Ui};
use murmur_proto::Failure;
use murmur_view::ViewError;

use super::{
    Viewer,
    content::Content,
    load::Heard,
    marks::Value,
    paper::{self, Paper},
    picture::Shown,
    prose::Prose,
    raster::{self, Letters},
    source,
    table::TableEdit,
    words::{changed_name, for_disk, is_jpeg},
    zoom::Zoom,
};
use crate::{app::App, kit, views::painted::Goes};

pub enum Edit {
    /// Whether it is Markdown, which has a preview.
    Prose(Box<Prose>, bool),
    Table(Box<TableEdit>),
    Paper(Box<Paper>),
}

/// What the new file is made of.
enum Work {
    Text(String),
    Picture(Shown, Value, Vec<Letters>),
}

impl Edit {
    pub fn is_changed(&self) -> bool {
        match self {
            Self::Prose(prose, _) => prose.is_changed(),
            Self::Table(table) => table.is_changed(),
            Self::Paper(paper) => paper.is_changed(),
        }
    }

    pub fn can_undo(&self) -> bool {
        match self {
            Self::Prose(prose, _) => prose.can_undo(),
            Self::Table(table) => table.can_undo(),
            Self::Paper(paper) => paper.can_undo(),
        }
    }

    /// One step back, or forward again.
    pub fn step(&mut self, is_back: bool) {
        match self {
            Self::Prose(prose, _) => prose.step(is_back),
            Self::Table(table) => table.step(is_back),
            Self::Paper(paper) => paper.step(is_back),
        }
    }

    pub fn take_keys(&mut self) {
        match self {
            Self::Prose(prose, _) => prose.takes_keys = prose.seen.is_none(),
            Self::Table(table) => table.grid.stage.takes_keys = true,
            Self::Paper(paper) => paper.zoom.stage.takes_keys = true,
        }
    }

    pub fn zoom(&mut self) -> Option<&mut Zoom> {
        match self {
            Self::Paper(paper) => Some(&mut paper.zoom),
            _ => None,
        }
    }

    /// `None` if it has no preview, and otherwise whether that is shown.
    pub fn preview(&self) -> Option<bool> {
        match self {
            Self::Prose(prose, true) => Some(prose.seen.is_some()),
            _ => None,
        }
    }

    pub fn show(&mut self, app: &App, ui: &mut Ui) -> Option<Goes> {
        match self {
            Self::Prose(prose, _) => return prose.show(app, ui),
            Self::Table(table) => table.show(ui),
            Self::Paper(paper) => paper.show(ui),
        }
        None
    }

    pub fn has_bar(&self) -> bool {
        !matches!(self, Self::Prose(prose, _) if !prose.hides)
    }

    pub fn bar(&mut self, ui: &mut Ui) {
        match self {
            Self::Prose(..) => {
                let words = "The file has hidden signs. The new file does not have them.";
                kit::note(ui, words);
            }
            Self::Table(table) => table.bar(ui),
            Self::Paper(paper) => paper.bar(ui),
        }
    }

    /// Returns whether the key was used.
    pub fn key(&mut self, ui: &Ui, key: Key, has_shift: bool) -> bool {
        match self {
            Self::Prose(..) => false,
            Self::Table(table) => table.key(ui, key, has_shift),
            Self::Paper(paper) => paper.key(ui, key, has_shift),
        }
    }
}

impl Viewer {
    pub(super) fn start_edit(&mut self, app: &App, ui: &Ui) {
        if self.find.is_some() {
            self.close_find(app, ui);
        }
        let name = self.name();
        let png = (!is_jpeg(&name)).then_some(".png");
        match &self.content {
            Some(Content::Plain(_, Some(text), is_code)) => {
                self.edit = Some(Edit::Prose(Box::new(Prose::new(text, *is_code)), false));
            }
            Some(Content::Markdown { text, .. }) => {
                self.edit = Some(Edit::Prose(Box::new(Prose::new(text, false)), true));
            }
            Some(Content::Table(table, Some(separator))) => {
                let start = table.grid.chosen();
                let edit = TableEdit::new(&table.rows, *separator, start);
                self.edit = Some(Edit::Table(Box::new(edit)));
            }
            Some(Content::Picture(picture)) => {
                let (shown, name) = (picture.shown.clone(), changed_name(&name, png, None));
                self.is_busy = true;
                self.beside(ui.ctx(), move |ctx| {
                    Heard::Base(Ok((paper::small_enough(ctx, shown), name)))
                });
            }
            Some(Content::Pages(pages)) => {
                let (number, make) = pages.edit();
                let name = changed_name(&name, Some(".png"), Some(number));
                self.is_busy = true;
                self.beside(ui.ctx(), move |ctx| {
                    let shown = make(ctx).map(|shown| paper::small_enough(ctx, shown));
                    Heard::Base(shown.map(|shown| (shown, name)))
                });
            }
            _ => {}
        }
    }

    /// Makes the new file, for a message or for the folder of the Human.
    pub(super) fn finish_edit(&mut self, ctx: &Context, folder: Option<PathBuf>) {
        let (name, work) = match &self.edit {
            None => return,
            Some(Edit::Prose(prose, _)) => (None, Work::Text(prose.made())),
            Some(Edit::Table(table)) => (None, Work::Text(table.made())),
            Some(Edit::Paper(paper)) => {
                let (base, value, letters) = paper.made(ctx);
                let name = Some(paper.name.clone());
                (name, Work::Picture(base, value, letters))
            }
        };
        let name = name.unwrap_or_else(|| changed_name(&self.name(), None, None));
        let name = for_disk(&name);
        self.is_busy = true;
        self.beside(ctx, move |_| {
            let contents = match work {
                Work::Text(text) => Ok(text.into_bytes()),
                Work::Picture(base, value, letters) => {
                    let made = raster::make(&base.picture, &value, &letters, is_jpeg(&name));
                    made.map_err(|_| source::failure(&ViewError::Unreadable))
                }
            };
            match folder {
                None => Heard::Made(contents.map(|contents| (name, contents))),
                Some(folder) => Heard::Saved(contents.and_then(|contents| {
                    write(&folder, &name, &contents).map_err(|error| unwritten(&folder, &error))
                })),
            }
        });
    }
}

fn unwritten(folder: &Path, error: &std::io::Error) -> Failure {
    Failure {
        code: "file.unusable".into(),
        message: "the new file could not be written".into(),
        why: error.to_string(),
        fix: format!("check that you can write to {}", folder.display()),
    }
}

/// Never in place of another file.
fn write(folder: &Path, name: &str, contents: &[u8]) -> std::io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let (start, end) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    let mut count = 1;
    loop {
        let path = folder.join(match count {
            1 => name.to_owned(),
            count => format!("{start} ({count}){end}"),
        });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let written = file.write_all(contents).and_then(|()| file.sync_all());
                if let Err(error) = written {
                    // Half of a file is no file.
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => count += 1,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_never_takes_the_place_of_another() {
        let folder = tempfile::tempdir().unwrap();
        let inside = folder.path().join("made");
        let one = write(&inside, "a changed.txt", b"1").unwrap();
        let other = write(&inside, "a changed.txt", b"2").unwrap();
        assert_eq!(fs::read(&one).unwrap(), b"1");
        assert_eq!(other.file_name().unwrap(), "a changed (2).txt");
        assert_eq!(fs::read(&other).unwrap(), b"2");
    }
}
