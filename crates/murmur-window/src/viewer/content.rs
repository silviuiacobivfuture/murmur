//! What is in the sheet while a file is looked at.

use eframe::egui::{Key, Ui};

use super::{
    formatted::Formatted,
    pages::Pages,
    picture::PictureView,
    plain::Plain,
    sheet::{self, Asks},
    stage::Stage,
    table::Table,
    zoom::Zoom,
};
use crate::app::App;

#[derive(Clone, Copy)]
pub struct Played {
    pub is_video: bool,
}

pub enum Content {
    Words(&'static str),
    Played(Played),
    /// With its source if it can be changed, and whether it is code.
    Plain(Box<Plain>, Option<String>, bool),
    /// It can be seen as it was written too.
    Markdown {
        formatted: Option<Box<Formatted>>,
        plain: Option<Box<Plain>>,
        text: String,
        exact: bool,
    },
    /// With what separates its cells, if it can be changed.
    Table(Box<Table>, Option<char>),
    Picture(Box<PictureView>),
    Pages(Box<Pages>),
}

impl Content {
    pub fn show(&mut self, app: &App, ui: &mut Ui, name: &str, is_asked: bool) -> Option<Asks> {
        match self {
            Self::Words(words) => sheet::words(ui, words),
            Self::Played(played) => return sheet::played(ui, *played, is_asked),
            Self::Plain(plain, ..) => plain.show(ui),
            Self::Markdown {
                formatted, plain, ..
            } => {
                if let Some(formatted) = formatted {
                    return formatted.show(app, ui).map(Asks::Goes);
                }
                if let Some(plain) = plain {
                    plain.show(ui);
                }
            }
            Self::Table(table, _) if table.rows.is_empty() => {
                sheet::words(ui, "This table has no rows.");
            }
            Self::Table(table, _) => {
                table.grid.show(ui, &table.rows);
            }
            Self::Picture(picture) => picture.show(ui, name),
            Self::Pages(pages) => pages.show(ui),
        }
        None
    }

    pub fn can_find(&self) -> bool {
        match self {
            Self::Table(table, _) => !table.rows.is_empty(),
            Self::Plain(..) | Self::Markdown { .. } => true,
            _ => false,
        }
    }

    pub fn can_edit(&self) -> bool {
        match self {
            Self::Plain(_, source, _) => source.is_some(),
            Self::Markdown { exact, .. } => *exact,
            Self::Table(_, separator) => separator.is_some(),
            Self::Picture(_) | Self::Pages(_) => true,
            Self::Words(_) | Self::Played(_) => false,
        }
    }

    /// Returns in how many places the words are.
    pub fn find(&mut self, app: &App, ui: &Ui, words: &str) -> usize {
        match self {
            Self::Plain(plain, ..) => plain.find(words),
            Self::Markdown {
                formatted, plain, ..
            } => match (formatted, plain) {
                (Some(formatted), _) => formatted.find(app, ui, words),
                (None, Some(plain)) => plain.find(words),
                (None, None) => 0,
            },
            Self::Table(table, _) => table.find(words),
            _ => 0,
        }
    }

    pub fn go_to_hit(&mut self, number: usize) {
        match self {
            Self::Plain(plain, ..) => plain.go_to_hit(number),
            Self::Markdown {
                formatted, plain, ..
            } => match (formatted, plain) {
                (Some(formatted), _) => formatted.go_to_hit(number),
                (None, Some(plain)) => plain.go_to_hit(number),
                (None, None) => {}
            },
            Self::Table(table, _) => table.go_to_hit(number),
            _ => {}
        }
    }

    pub fn zoom(&mut self) -> Option<&mut Zoom> {
        match self {
            Self::Picture(picture) => Some(&mut picture.zoom),
            Self::Pages(pages) => Some(&mut pages.zoom),
            _ => None,
        }
    }

    pub fn stage(&mut self) -> Option<&mut Stage> {
        match self {
            Self::Words(_) | Self::Played(_) => None,
            Self::Plain(plain, ..) => Some(&mut plain.stage),
            Self::Markdown {
                formatted, plain, ..
            } => match (formatted, plain) {
                (Some(formatted), _) => Some(&mut formatted.stage),
                (None, plain) => plain.as_mut().map(|plain| &mut plain.stage),
            },
            Self::Table(table, _) => Some(&mut table.grid.stage),
            Self::Picture(picture) => Some(&mut picture.zoom.stage),
            Self::Pages(pages) => Some(&mut pages.zoom.stage),
        }
    }

    /// Such as the page that is looked at.
    pub fn place(&self) -> Option<String> {
        match self {
            Self::Pages(pages) => Some(pages.place()),
            _ => None,
        }
    }

    /// The word that changes between Markdown with its formats and as it was written.
    pub fn turn(&self) -> Option<&'static str> {
        match self {
            Self::Markdown { formatted, .. } => Some(match formatted {
                Some(_) => "Show its text",
                None => "Show its formats",
            }),
            _ => None,
        }
    }

    pub fn turn_over(&mut self) {
        if let Self::Markdown {
            formatted,
            plain,
            text,
            ..
        } = self
        {
            match formatted.take() {
                Some(_) => *plain = Some(Box::new(Plain::new(text, None))),
                None => (*formatted, *plain) = (Some(Box::new(Formatted::new(text))), None),
            }
        }
    }

    /// What is said below the file.
    pub fn bar(&self, ui: &mut Ui) {
        if let Self::Table(table, _) = self {
            table.bar(ui);
        }
    }

    pub fn has_bar(&self) -> bool {
        matches!(self, Self::Table(table, _) if table.grid.chosen().is_some())
    }

    /// The arrows of a table move its cell, while it has the keys.
    pub fn key(&mut self, ui: &Ui, key: Key) -> bool {
        match self {
            Self::Table(table, _) if table.grid.stage.has_keys(ui) => {
                table.grid.key(&table.rows, key)
            }
            _ => false,
        }
    }
}
