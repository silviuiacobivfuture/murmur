//! The keys of murmur in a stream: Moonlight shows another machine of the Human, and the key
//! arrived at the one in front of them.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// What a key of murmur does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyAct {
    Copy,
    Add,
    Paste,
}

impl KeyAct {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Add => "add",
            Self::Paste => "paste",
        }
    }
}

/// The computer that Moonlight shows, as far as its window and its command say it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamOf {
    pub names: Vec<String>,
    pub addresses: Vec<IpAddr>,
}

/// More than Moonlight can name.
const MOST: usize = 16;

impl StreamOf {
    /// Whether it says anything, and no more than it could.
    pub fn is_valid(&self) -> bool {
        let count = self.names.len() + self.addresses.len();
        (1..=MOST).contains(&count) && self.names.iter().all(|name| name.len() <= 255)
    }

    /// Whether one of the names is this one, also with a domain after it.
    pub fn has_name(&self, wanted: &str) -> bool {
        let first = |name: &str| name.split('.').next().unwrap_or_default().to_lowercase();
        !wanted.is_empty() && self.names.iter().any(|name| first(name) == first(wanted))
    }
}

/// What became of the key there. Never what was copied.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pressed {
    /// Such as "2 files". Empty if the same key did it there already.
    pub found: String,
    /// The Human still has to paste it there.
    #[serde(skip_serializing_if = "crate::room::is_false")]
    pub by_hand: bool,
    /// It takes long, and goes on there.
    #[serde(skip_serializing_if = "crate::room::is_false")]
    pub goes_on: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_same_with_a_domain_and_in_capitals() {
        let of = |name: &str| StreamOf {
            names: vec![name.into()],
            addresses: Vec::new(),
        };
        assert!(of("DESK").has_name("desk") && of("desk.local").has_name("Desk"));
        assert!(!of("desk2").has_name("desk") && !of("").has_name(""));
        assert!(!StreamOf::default().is_valid() && of("desk").is_valid());
        assert!(!of(&"a".repeat(256)).is_valid());
    }
}
