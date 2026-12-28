//! The views of the window and their order in the navigation.

use serde::{Deserialize, Serialize};

use crate::icons;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum View {
    #[default]
    Overview,
    Conversations,
    Clipboard,
    Transfers,
    Teams,
    Approvals,
    Settings,
    /// Of one agent. It is opened from others and has no place among them.
    Work,
}

impl View {
    pub const ALL: [Self; 7] = [
        Self::Overview,
        Self::Conversations,
        Self::Clipboard,
        Self::Transfers,
        Self::Teams,
        Self::Approvals,
        Self::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Conversations => "Conversations",
            Self::Clipboard => "Clipboard",
            Self::Transfers => "Transfers",
            Self::Teams => "Teams",
            Self::Approvals => "Approvals",
            Self::Settings => "Settings",
            Self::Work => "Work",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Overview => icons::SQUARES_FOUR,
            Self::Conversations => icons::CHAT_TEXT,
            Self::Clipboard => icons::CLIPBOARD_TEXT,
            Self::Transfers => icons::ARROWS_DOWN_UP,
            Self::Teams => icons::USERS_THREE,
            Self::Approvals => icons::SHIELD_CHECK,
            Self::Settings => icons::GEAR,
            Self::Work => icons::WRENCH,
        }
    }
}
