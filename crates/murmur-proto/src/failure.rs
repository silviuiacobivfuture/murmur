//! Errors of murmur, as clients get them.

use std::fmt;

use murmur_core::Diagnostic;
use serde::{Deserialize, Serialize};

/// An error in transit to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub code: String,
    pub message: String,
    pub why: String,
    pub fix: String,
}

impl Failure {
    /// In how many seconds the same can work, if Plane had too many requests. Then
    /// nothing is wrong with what was sent. The sentence says it, which is how it also
    /// gets here from an older daemon; a test holds it to that of `PlaneError`.
    pub fn wait(&self) -> Option<u64> {
        if self.code != "plane.rate_limit" {
            return None;
        }
        let (_, rest) = self.why.rsplit_once(" in ")?;
        rest.strip_suffix(" s")?.parse().ok()
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "error[{}]: {}\n  why: {}\n  fix: {}",
            self.code, self.message, self.why, self.fix
        )
    }
}

impl<E: Diagnostic> From<&E> for Failure {
    fn from(error: &E) -> Self {
        Self {
            code: error.code().into(),
            message: error.to_string(),
            why: error.why(),
            fix: error.fix(),
        }
    }
}
