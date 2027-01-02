//! Whether new agents get a terminal window: one choice of the Human for all of their
//! machines, and one for a machine that differs.

use serde::{Deserialize, Serialize};

/// The setting, for every interface that offers it.
pub const START_WINDOWS: &str = "Show a terminal window for new agents";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartWindows {
    /// For all machines of the Human.
    pub all: bool,
    /// For this machine alone. `None`: as for all.
    pub own: Option<bool>,
    /// No window can open here now: nobody is at the desktop, or there is no terminal.
    pub no_window: bool,
    /// An agent cannot run here without a window.
    pub no_background: bool,
}

impl Default for StartWindows {
    fn default() -> Self {
        Self {
            all: true,
            own: None,
            no_window: false,
            no_background: false,
        }
    }
}

impl StartWindows {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// What the Human chose for this machine.
    pub fn wanted(&self) -> bool {
        self.own.unwrap_or(self.all)
    }

    /// Whether murmur opens a window for the next agent here, if nobody says more. If none
    /// can open then, the start itself goes to the background and says so.
    pub fn shows(&self) -> bool {
        self.wanted() || self.no_background
    }

    /// What happens on the machine with this. The page has the same words.
    pub fn about(&self, machine: &str) -> String {
        match (self.wanted(), self.no_window, self.no_background) {
            (_, true, true) => format!(
                "{machine} cannot start an agent now. It needs a window, and none can open there."
            ),
            (true, true, false) => format!(
                "No window can open on {machine} now. Until one can, new agents run there in the \
                 background."
            ),
            (true, false, _) => {
                format!("On {machine}, a window opens. You can watch the agent and type to it.")
            }
            (false, _, true) => format!(
                "{machine} cannot run an agent without a window. So a window opens there in any \
                 case."
            ),
            (false, _, false) => format!(
                "On {machine}, new agents run in the background. You see them in murmur, and can \
                 open a window later."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_can_differ_and_does_what_is_possible() {
        let usual = StartWindows::default();
        assert!(usual.shows());
        let hidden = StartWindows {
            all: false,
            ..usual
        };
        assert!(!hidden.shows());
        let differs = StartWindows {
            own: Some(true),
            ..hidden
        };
        assert!(differs.shows());
        // Where it cannot run without a window, one opens in any case.
        let no_background = true;
        let only_window = StartWindows {
            no_background,
            ..hidden
        };
        assert!(only_window.shows());
        assert!(only_window.about("laptop").contains("in any case"));
    }

    #[test]
    fn an_older_machine_says_nothing_and_opens_windows() {
        let read: StartWindows = serde_json::from_str("{}").unwrap();
        assert!(read.is_default() && read.shows());
    }
}
