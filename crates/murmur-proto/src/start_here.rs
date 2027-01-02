//! Why no agent can start on a machine now, and what helps. The window, the page and the
//! terminal say the same. What only needs a yes of the Human is not here: the sheet for a
//! new agent asks for it.

use murmur_core::Label;

use crate::{ClaudeThere, MachineInfo};

/// The button that starts one, everywhere.
pub const NEW_AGENT: &str = "New agent";
/// The second way: a Claude that somebody opened already.
pub const ADD_CLAUDE: &str = "Add a Claude that is open";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartLack {
    Offline,
    /// It runs a murmur that says nothing about starts.
    Old,
    NoClaude,
    NoPlugin,
}

impl StartLack {
    /// `None` if one can start, perhaps after a yes. Of a machine of somebody else nothing is
    /// known: they decide.
    pub fn of(machine: &MachineInfo) -> Option<Self> {
        if machine.is_foreign {
            return None;
        }
        if !machine.online {
            return Some(Self::Offline);
        }
        let Some(facts) = &machine.facts else {
            return (!machine.is_this).then_some(Self::Old);
        };
        match facts.tools.map(|tools| tools.claude) {
            Some(ClaudeThere::Missing) => Some(Self::NoClaude),
            Some(ClaudeThere::NoPlugin) => Some(Self::NoPlugin),
            Some(ClaudeThere::Ready) | None => None,
        }
    }

    pub fn words(self, machine: &Label) -> String {
        match self {
            Self::Offline => {
                format!("{machine} is offline. Turn it on. murmur then sees it by itself.")
            }
            Self::Old => format!("{machine} needs a newer murmur. Type `murmur update` there."),
            Self::NoClaude => {
                format!("{machine} has no Claude Code. Install it there from this address.")
            }
            Self::NoPlugin => format!(
                "Claude Code on {machine} does not know murmur. Type `murmur plugin install` there."
            ),
        }
    }

    /// What one press copies, to do it there.
    pub fn copy(self) -> Option<&'static str> {
        match self {
            Self::Offline => None,
            Self::Old => Some("murmur update"),
            Self::NoClaude => Some("https://claude.com/claude-code"),
            Self::NoPlugin => Some("murmur plugin install"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reason_names_the_machine_and_a_way_out() {
        let desk: Label = "desk".parse().unwrap();
        for lack in [
            StartLack::Offline,
            StartLack::Old,
            StartLack::NoClaude,
            StartLack::NoPlugin,
        ] {
            let words = lack.words(&desk);
            assert!(words.contains("desk"), "{words}");
            assert!(!words.contains("/murmur"), "{words}");
            // Without something to copy, the words alone say what to do.
            assert!(lack.copy().is_some() || words.contains("Turn it on"));
        }
    }
}
