//! murmur notices new versions by itself and asks. One answer counts for all of
//! the Human's machines.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

/// How often a machine looks for a new version.
pub const UPDATE_CHECK_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// "Later" asks again after this long.
pub const UPDATE_LATER_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// Of what is new, in characters.
pub const MAX_RELEASE_NOTES: usize = 4_000;

/// A version that can be installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// What is new, as plain text.
    #[serde(default)]
    pub notes: String,
}

/// What the Human said about a version. "Now" is `Request::Update`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateAnswer {
    Later,
    /// Not this version. The next one is told again.
    Skip,
}

/// For display, while a newer version than that of some machine is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateNotice {
    pub release: Release,
    /// Those of the Human's machines that would get it.
    pub machines: Vec<Label>,
    /// `None` while the question is open.
    #[serde(default)]
    pub answer: Option<UpdateAnswer>,
}
