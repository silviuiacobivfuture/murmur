//! The views of the window and their order in the navigation, as on the page.

use serde::{Deserialize, Serialize};

use crate::icons;

/// The other names are those of earlier versions, which a remembered place can
/// still have.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum View {
    #[default]
    #[serde(alias = "Approvals")]
    Home,
    #[serde(alias = "Overview")]
    Agents,
    #[serde(alias = "Conversations")]
    Messages,
    Teams,
    Clipboard,
    Transfers,
    Settings,
    /// All rooms of this machine, and a page for the one that is shown.
    Rooms,
    /// What one agent did. Reached through the agent, not in the navigation.
    Work,
    Tasks,
    /// One of them, reached through the list.
    Task,
    /// Where they are kept, reached through the settings.
    Plane,
}

impl View {
    /// All that can be opened by themselves.
    pub const ALL: [Self; 9] = [
        Self::Home,
        Self::Agents,
        Self::Tasks,
        Self::Messages,
        Self::Teams,
        Self::Clipboard,
        Self::Transfers,
        Self::Settings,
        Self::Rooms,
    ];
    /// Those with a place in the navigation.
    pub const TABS: [Self; 5] = [
        Self::Home,
        Self::Agents,
        Self::Messages,
        Self::Clipboard,
        Self::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Agents => "Agents",
            Self::Messages => "Messages",
            Self::Teams => "Teams",
            Self::Clipboard => "Clipboard",
            Self::Transfers => "Transfers",
            Self::Settings => "Settings",
            Self::Rooms => "Rooms",
            Self::Work => "Work",
            Self::Tasks => "Tasks",
            Self::Task => "Task",
            Self::Plane => "Plane",
        }
    }

    /// What it was called before. Whoever types that still finds it.
    fn former(self) -> &'static str {
        match self {
            Self::Home => "approvals",
            Self::Agents => "overview",
            Self::Messages => "conversations",
            _ => "",
        }
    }

    pub fn is_called(self, query: &str) -> bool {
        self.name().to_lowercase().contains(query)
            || (!query.is_empty() && self.former().contains(query))
    }

    /// The place in the navigation that leads to it.
    pub fn tab(self) -> Self {
        match self {
            Self::Work | Self::Tasks | Self::Task => Self::Agents,
            Self::Teams => Self::Messages,
            Self::Transfers => Self::Clipboard,
            Self::Plane | Self::Rooms => Self::Settings,
            other => other,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Home => icons::HOUSE,
            Self::Agents => icons::ROBOT,
            Self::Messages => icons::CHAT_TEXT,
            Self::Teams => icons::USERS_THREE,
            Self::Clipboard => icons::CLIPBOARD_TEXT,
            Self::Transfers => icons::ARROWS_DOWN_UP,
            Self::Settings => icons::GEAR,
            Self::Rooms => icons::STACK,
            Self::Work => icons::WRENCH,
            Self::Tasks | Self::Task | Self::Plane => icons::CHECK_SQUARE,
        }
    }
}
