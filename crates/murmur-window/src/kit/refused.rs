//! What is wrong with something that was typed.

use murmur_core::NameError;

/// Why a text is refused, and one that would be right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub what: String,
    pub why: String,
    pub instead: Option<String>,
}

/// What is wrong with a name says enough.
impl From<&NameError> for Refused {
    fn from(error: &NameError) -> Self {
        Self {
            what: error.to_string(),
            why: String::new(),
            instead: error.free.as_ref().map(ToString::to_string),
        }
    }
}
