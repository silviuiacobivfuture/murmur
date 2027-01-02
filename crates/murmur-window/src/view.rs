//! The views of the window and their order in the navigation, as on the page.

use serde::{Deserialize, Serialize};

use crate::icons;

/// The other names are those of earlier versions, which a remembered place can
/// still have.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum View {
    /// What waits for the Human, which is called the Inbox.
    #[default]
    #[serde(alias = "Approvals")]
    Home,
    #[serde(alias = "Overview")]
    Agents,
    #[serde(alias = "Conversations")]
    Messages,
    Clipboard,
    Transfers,
    Settings,
    /// All rooms of this machine, and a page for the one that is shown.
    Rooms,
    Machines,
    /// What murmur did on them, how they were, and who reaches whom.
    Log,
    /// One of them, reached through the list.
    Machine,
    /// Those that have no place at the bottom of a narrow window.
    More,
    /// What one agent did. Reached through the agent, not in the navigation.
    Work,
    Tasks,
    /// One of them, reached through the list.
    Task,
    /// Where they are kept, reached through the settings.
    Plane,
    /// What is left to do until the room works, reached through the Inbox and the settings.
    Guide,
    /// Search over everything, and what was decided. Reached through the actions.
    Search,
    /// What agents have to know, reached through the settings, a room and an agent.
    Text,
    /// A room of somebody else, reached through the rooms and chats.
    Shared,
    /// The chat with the one agent that is in no room, reached through the chats.
    Router,
    /// The chat with another person, reached through the chats.
    Person,
}

impl View {
    /// All that can be opened by themselves.
    pub const ALL: [Self; 10] = [
        Self::Home,
        Self::Messages,
        Self::Tasks,
        Self::Machines,
        Self::Rooms,
        Self::Agents,
        Self::Clipboard,
        Self::Transfers,
        Self::Log,
        Self::Settings,
    ];
    /// Those in the navigation at the side. The numbers open them in this order: what the
    /// Human does each day, where agents are, and the tools.
    pub const TABS: [Self; 9] = [
        Self::Home,
        Self::Messages,
        Self::Tasks,
        Self::Machines,
        Self::Rooms,
        Self::Agents,
        Self::Clipboard,
        Self::Log,
        Self::Settings,
    ];
    /// Whether a group of them begins here.
    pub fn begins(self) -> bool {
        matches!(self, Self::Machines | Self::Clipboard)
    }

    /// Those at the bottom of a narrow window.
    pub const BELOW: [Self; 5] = [
        Self::Home,
        Self::Messages,
        Self::Tasks,
        Self::Agents,
        Self::More,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Home => "Inbox",
            Self::Agents => "Agents",
            Self::Messages => "Chats",
            Self::Clipboard => "Clipboard",
            Self::Transfers => "Transfers",
            Self::Settings => "Settings",
            Self::Rooms => "Rooms",
            Self::Machines => "Machines",
            Self::Log => "Log",
            Self::Machine => "Machine",
            Self::More => "More",
            Self::Work => "Work",
            Self::Tasks => "Tasks",
            Self::Task => "Task",
            Self::Plane => "Plane",
            Self::Guide => "Set up your room",
            Self::Search => "Search",
            Self::Text => "Text for agents",
            Self::Shared => "Shared room",
            Self::Router => "Router",
            Self::Person => "Chat with a person",
        }
    }

    /// What it was called before. Whoever types that still finds it.
    fn former(self) -> &'static str {
        match self {
            Self::Home => "home approvals",
            Self::Agents => "overview",
            Self::Messages => "messages conversations",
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
            Self::Work => Self::Agents,
            Self::Task => Self::Tasks,
            Self::Router => Self::Messages,
            Self::Machine => Self::Machines,
            Self::Shared => Self::Rooms,
            Self::Person => Self::Messages,
            Self::Transfers => Self::Clipboard,
            Self::Plane | Self::Text => Self::Settings,
            Self::Guide | Self::Search => Self::Home,
            other => other,
        }
    }

    /// The same at the bottom of a narrow window.
    pub fn below(self) -> Self {
        let tab = self.tab();
        match Self::BELOW.contains(&tab) {
            true => tab,
            false => Self::More,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Home => icons::TRAY,
            Self::Agents => icons::ROBOT,
            Self::Messages => icons::CHAT_TEXT,
            Self::Clipboard => icons::CLIPBOARD_TEXT,
            Self::Transfers => icons::ARROWS_DOWN_UP,
            Self::Settings => icons::GEAR,
            Self::Rooms => icons::STACK,
            Self::Machines | Self::Machine => icons::DESKTOP,
            Self::Log => icons::CLOCK,
            Self::More => icons::DOTS_THREE_VERTICAL,
            Self::Work => icons::WRENCH,
            Self::Tasks | Self::Task | Self::Plane | Self::Guide => icons::CHECK_SQUARE,
            Self::Search => icons::MAGNIFYING_GLASS,
            Self::Text => icons::FILE,
            Self::Shared => icons::USER_CHECK,
            Self::Router => icons::TREE_STRUCTURE,
            Self::Person => icons::USER,
        }
    }
}
