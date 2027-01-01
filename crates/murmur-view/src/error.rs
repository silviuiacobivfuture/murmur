use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewError {
    /// It is broken, or uses something that murmur does not know.
    Unreadable,
    /// It opens only with a password.
    Protected,
    TooLarge,
    TooSlow,
    /// The document has no page with this number.
    NoPage,
    /// The process that reads files did not start, or the file could not be given to it.
    Io(String),
}

impl fmt::Display for ViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreadable => "this file cannot be shown",
            Self::Protected => "this file has a password",
            Self::TooLarge => "this file is too large to show",
            Self::TooSlow => "it took too long to show this file",
            Self::NoPage => "there is no such page in this file",
            Self::Io(_) => "murmur could not read the file",
        })
    }
}

impl std::error::Error for ViewError {}

impl Diagnostic for ViewError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unreadable => "view.unreadable",
            Self::Protected => "view.protected",
            Self::TooLarge => "view.too_large",
            Self::TooSlow => "view.too_slow",
            Self::NoPage => "view.no_page",
            Self::Io(_) => "view.io",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Unreadable => "it is damaged, or has something that murmur does not know",
            Self::Protected => "murmur opens only files without a password",
            Self::TooLarge => "the limit is 32 MB",
            Self::TooSlow => "the limit is 10 seconds",
            Self::NoPage => "the file has fewer pages",
            Self::Io(detail) => detail,
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NoPage => "open the file again",
            Self::Io(_) => "try again; if it repeats, run `murmur doctor`",
            _ => "save it instead, and open it in another program",
        }
        .into()
    }
}

/// What the process that read the file ends with.
const CODES: [(u8, ViewError); 4] = [
    (11, ViewError::Unreadable),
    (12, ViewError::Protected),
    (13, ViewError::TooLarge),
    (14, ViewError::NoPage),
];

impl ViewError {
    pub(crate) fn exit_code(&self) -> u8 {
        let code = CODES.iter().find(|(_, error)| error == self);
        code.map_or(1, |(code, _)| *code)
    }

    /// Any other end is a crash, which only a broken file causes.
    pub(crate) fn of_exit(code: Option<i32>) -> Self {
        let error = CODES
            .iter()
            .find(|(known, _)| Some(i32::from(*known)) == code);
        error.map_or(Self::Unreadable, |(_, error)| error.clone())
    }
}
