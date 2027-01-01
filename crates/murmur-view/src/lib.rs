//! Reads files that other people sent, to show them: what kind a file is, its text, the
//! rows of a table, and the pages of a PDF as pictures.
//!
//! Everything that looks into such a file runs in a process of its own (`child`), with
//! limits on time and memory. `Viewer` starts it and gets the result.

pub mod child;
mod error;
mod kind;
mod limits;
mod office;
mod pdf;
mod table;
mod text;
mod viewer;

pub use error::ViewError;
pub use kind::{Kind, kind, language};
pub use limits::{MAX_FILE, MAX_TEXT, MAX_WIDTH, MIN_WIDTH};
pub use table::write as write_table;
pub use viewer::Viewer;

use serde::{Deserialize, Serialize};

/// What the viewer shows of a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub name: String,
    /// In bytes, of the whole file.
    pub size: u64,
    /// There is more in the file than is here.
    pub cut: bool,
    /// The text or the rows are all that the file has, so it can be changed and written
    /// again without a loss.
    pub exact: bool,
    #[serde(flatten)]
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    /// PNG, JPEG, GIF or WebP. murmur makes small copies of these elsewhere.
    Picture,
    /// Width and height of each page, in points.
    Pdf {
        pages: Vec<[f32; 2]>,
    },
    Markdown {
        text: String,
    },
    /// The language is a short name in small letters, such as `rust`.
    Code {
        language: String,
        text: String,
    },
    Text {
        text: String,
    },
    Table {
        /// `,`, `;` or a tab.
        separator: char,
        rows: Vec<Vec<String>>,
    },
    /// Only the text of a document. Its format is an ending, such as `docx`.
    Office {
        format: String,
        text: String,
    },
    Sound,
    Video,
    /// Nothing that can be shown.
    Other,
}

#[cfg(test)]
mod samples;
#[cfg(test)]
mod tests;
