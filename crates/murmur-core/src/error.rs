//! The error format shared by every murmur interface.

use std::fmt;

use crate::NameError;

/// An error a person or agent can act on.
pub trait Diagnostic: std::error::Error {
    /// Stable, documented identifier such as `address.invalid`.
    fn code(&self) -> &'static str;
    /// Why it happened.
    fn why(&self) -> String;
    /// What to do about it.
    fn fix(&self) -> String;
}

/// Renders a diagnostic in the standard three-line form.
pub fn render(error: &dyn Diagnostic) -> String {
    format!(
        "error[{}]: {}\n  why: {}\n  fix: {}",
        error.code(),
        error,
        error.why(),
        error.fix()
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// Where a name is looked up. Where one is given, it is `Name`.
    InvalidLabel(String),
    Name(NameError),
    InvalidAddress(String),
    UnknownPolicy(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(error) => error.fmt(f),
            Self::InvalidLabel(v) => write!(f, "{v:?} is not a valid name"),
            Self::InvalidAddress(v) => write!(f, "{v:?} is not a valid agent address"),
            Self::UnknownPolicy(v) => write!(f, "{v:?} is not a receive policy"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<NameError> for CoreError {
    fn from(error: NameError) -> Self {
        Self::Name(error)
    }
}

impl Diagnostic for CoreError {
    fn code(&self) -> &'static str {
        match self {
            Self::Name(error) => error.code(),
            Self::InvalidLabel(_) => "name.invalid",
            Self::InvalidAddress(_) => "address.invalid",
            Self::UnknownPolicy(_) => "policy.unknown",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Name(error) => return error.why(),
            Self::InvalidLabel(_) => {
                "names are 1 to 63 lowercase letters, digits or hyphens, \
                 and cannot start or end with a hyphen"
            }
            Self::InvalidAddress(_) => "an address names both the agent and its machine",
            Self::UnknownPolicy(_) => "the policies are ask, auto, inbox and block",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Name(error) => return error.fix(),
            Self::InvalidLabel(_) => "choose a name such as build-box",
            Self::InvalidAddress(_) => {
                "use agent@machine, such as reviewer@laptop, or @all for every agent, or @ and the \
                 key of a project for its agents"
            }
            Self::UnknownPolicy(_) => "use ask to approve each message yourself",
        }
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_standard_form() {
        let text = render(&CoreError::UnknownPolicy("yolo".into()));
        assert!(text.starts_with("error[policy.unknown]: \"yolo\""));
        assert!(text.contains("\n  why: ") && text.contains("\n  fix: "));
    }
}
