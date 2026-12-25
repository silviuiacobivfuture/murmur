//! How a desktop tells its user that something needs them.

use std::fmt;

use serde::{Deserialize, Serialize};

/// System notifications on one machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Popups {
    /// It closes by itself, and a click opens murmur.
    #[default]
    Simple,
    /// With Allow and Deny.
    Buttons,
    Off,
}

impl Popups {
    pub const ALL: [Self; 3] = [Self::Simple, Self::Buttons, Self::Off];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Buttons => "buttons",
            Self::Off => "off",
        }
    }

    /// For every interface that lets the Human choose.
    pub fn about(self) -> &'static str {
        match self {
            Self::Simple => {
                "A notification closes by itself, and a click opens murmur. You see the reason \
                 there before you decide."
            }
            Self::Buttons => {
                "Notifications have Allow and Deny. Quicker, but easier to press by mistake, \
                 and with dunst they open a menu that takes the keyboard."
            }
            Self::Off => {
                "No notifications. Agents wait until you open murmur or look at its status bar."
            }
        }
    }
}

impl fmt::Display for Popups {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
