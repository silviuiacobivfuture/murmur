//! Names of machines and agents, and the `agent@machine` address.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::CoreError;

const MAX_LABEL: usize = 63;

/// A validated machine or agent name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Label(String);

impl Label {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Label {
    type Error = CoreError;

    fn try_from(value: String) -> Result<Self, CoreError> {
        let valid = (1..=MAX_LABEL).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !value.starts_with('-')
            && !value.ends_with('-');
        if valid {
            Ok(Self(value))
        } else {
            Err(CoreError::InvalidLabel(value))
        }
    }
}

impl FromStr for Label {
    type Err = CoreError;

    fn from_str(value: &str) -> Result<Self, CoreError> {
        value.to_owned().try_into()
    }
}

impl From<Label> for String {
    fn from(label: Label) -> Self {
        label.0
    }
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a message goes: one agent on one machine.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub struct Address {
    pub agent: Label,
    pub machine: Label,
}

impl FromStr for Address {
    type Err = CoreError;

    fn from_str(value: &str) -> Result<Self, CoreError> {
        let (agent, machine) = value
            .split_once('@')
            .ok_or_else(|| CoreError::InvalidAddress(value.into()))?;
        Ok(Self {
            agent: agent.parse()?,
            machine: machine.parse()?,
        })
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.agent, self.machine)
    }
}

/// Who a message is for: `agent@machine`, `@all` for every agent of the room, or a
/// project such as `@shop` for those that work in it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Recipient {
    Agent(Address),
    Group(Label),
}

impl FromStr for Recipient {
    type Err = CoreError;

    fn from_str(value: &str) -> Result<Self, CoreError> {
        match value.strip_prefix('@') {
            Some(group) => group.parse().map(Self::Group),
            None => value.parse().map(Self::Agent),
        }
    }
}

impl TryFrom<String> for Recipient {
    type Error = CoreError;

    fn try_from(value: String) -> Result<Self, CoreError> {
        value.parse()
    }
}

impl From<Recipient> for String {
    fn from(recipient: Recipient) -> Self {
        recipient.to_string()
    }
}

impl fmt::Display for Recipient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Agent(address) => address.fmt(f),
            Self::Group(group) => write!(f, "@{group}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_round_trips() {
        let address: Address = "reviewer@build-box".parse().unwrap();
        assert_eq!(address.to_string(), "reviewer@build-box");
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            "", "a", "@", "a@", "@b", "A@b", "a@b@c", "-a@b", "a@b-", "a b@c",
        ] {
            assert!(bad.parse::<Address>().is_err(), "{bad:?} was accepted");
        }
        assert!("a".repeat(64).parse::<Label>().is_err());
    }

    #[test]
    fn recipients_are_agents_or_groups() {
        for text in ["reviewer@laptop", "@frontend"] {
            assert_eq!(text.parse::<Recipient>().unwrap().to_string(), text);
        }
        for bad in ["frontend", "@", "@a@b"] {
            assert!(bad.parse::<Recipient>().is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn deserializing_validates() {
        assert!(serde_json::from_str::<Label>("\"../etc\"").is_err());
    }
}
