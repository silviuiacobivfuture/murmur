//! Each type of notification, so that the Human can turn each one on and off by itself.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use murmur_core::Sound;
use serde::{Deserialize, Deserializer, Serialize};

use super::{SoundCall, SoundKind, SoundSettings};

/// In the order in which the screens show them, by group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewsKind {
    Message,
    Question,
    Permission,
    Change,
    Task,
    SignIn,
    Limit,
    Person,
    PersonWrote,
    AgentWish,
    WishAnswer,
    RoomWish,
    RoomAnswer,
    SharedMessage,
    SharedQuestion,
    SharedPermission,
    Access,
    Stopped,
    Stuck,
    Leaderless,
    NotSent,
    Problem,
    Answer,
    Offline,
    DiskFull,
    TooHot,
    MemoryShort,
    PageMoved,
    TurnEnded,
    TaskDone,
    Received,
    Sent,
    Paste,
    Version,
}

impl NewsKind {
    pub const ALL: [Self; 34] = [
        Self::Message,
        Self::Question,
        Self::Permission,
        Self::Change,
        Self::Task,
        Self::SignIn,
        Self::Limit,
        Self::Person,
        Self::PersonWrote,
        Self::AgentWish,
        Self::WishAnswer,
        Self::RoomWish,
        Self::RoomAnswer,
        Self::SharedMessage,
        Self::SharedQuestion,
        Self::SharedPermission,
        Self::Access,
        Self::Stopped,
        Self::Stuck,
        Self::Leaderless,
        Self::NotSent,
        Self::Problem,
        Self::Answer,
        Self::Offline,
        Self::DiskFull,
        Self::TooHot,
        Self::MemoryShort,
        Self::PageMoved,
        Self::TurnEnded,
        Self::TaskDone,
        Self::Received,
        Self::Sent,
        Self::Paste,
        Self::Version,
    ];

    /// Its name, its group, its title and what it is about.
    fn parts(self) -> (&'static str, SoundKind, &'static str, &'static str) {
        use SoundKind::{Answers, Done, Files, Machines, Needs, People, Trouble};
        match self {
            Self::Message => (
                "message",
                Needs,
                "A message needs your yes",
                "An agent wants to write to another agent.",
            ),
            Self::Question => (
                "question",
                Needs,
                "An agent asks you",
                "It waits for your answer.",
            ),
            Self::Permission => (
                "permission",
                Needs,
                "Claude asks for a permission",
                "Or it asks you to choose something.",
            ),
            Self::Change => (
                "change",
                Needs,
                "An agent wants to change something",
                "Roles, settings, texts or a typed command.",
            ),
            Self::Task => (
                "task",
                Needs,
                "A task needs you",
                "It waits for your yes or your answer.",
            ),
            Self::SignIn => (
                "sign_in",
                Needs,
                "A device signed in on the page",
                "Somebody typed the password of murmur there.",
            ),
            Self::Limit => (
                "limit",
                Needs,
                "A limit is reached, or a rule ends",
                "You set both. An agent waits, or asks you again.",
            ),
            Self::Person => (
                "person",
                People,
                "Another person needs you",
                "Messages, wishes and questions of other people in your rooms.",
            ),
            Self::PersonWrote => (
                "person_wrote",
                People,
                "A person wrote to you",
                "To you, and not to an agent.",
            ),
            Self::AgentWish => (
                "agent_wish",
                People,
                "A person asks for an agent",
                "You decide which agent they get, and for how long.",
            ),
            Self::WishAnswer => (
                "wish_answer",
                People,
                "A person answered your request",
                "They lend you an agent or say no, or they ended it.",
            ),
            Self::RoomWish => (
                "room_wish",
                People,
                "Somebody on your net asks you",
                "To join a room of yours, or for an agent.",
            ),
            Self::RoomAnswer => (
                "room_answer",
                People,
                "Somebody on your net answered",
                "To your request to join a room, or for an agent.",
            ),
            Self::SharedMessage => (
                "shared_message",
                People,
                "A message waits in a shared room",
                "Somebody gave you access to their agents. It waits for a yes there.",
            ),
            Self::SharedQuestion => (
                "shared_question",
                People,
                "An agent asks in a shared room",
                "It is an agent of the person who gave you access.",
            ),
            Self::SharedPermission => (
                "shared_permission",
                People,
                "Claude asks in a shared room",
                "For a permission or a choice, for an agent of somebody else.",
            ),
            Self::Access => (
                "access",
                People,
                "Access to a room began or ended",
                "Somebody gave you access to their agents, or it ended.",
            ),
            Self::Stopped => (
                "stopped",
                Trouble,
                "An agent stopped",
                "It ended with an error, or went offline while it worked.",
            ),
            Self::Stuck => (
                "stuck",
                Trouble,
                "A task is stuck",
                "Nobody works on it, or its agent is away.",
            ),
            Self::Leaderless => (
                "leaderless",
                Trouble,
                "A room has no lead",
                "murmur can start none, and needs you.",
            ),
            Self::NotSent => (
                "not_sent",
                Trouble,
                "A file failed",
                "It was not sent or not received.",
            ),
            Self::Problem => (
                "problem",
                Trouble,
                "murmur has a problem",
                "Something in murmur did not work.",
            ),
            Self::Answer => (
                "answer",
                Answers,
                "An agent answered you",
                "The answer to a message that you wrote.",
            ),
            Self::Offline => (
                "offline",
                Machines,
                "A machine went offline",
                "One of your machines cannot be reached.",
            ),
            Self::DiskFull => ("disk_full", Machines, "A disk is almost full", ""),
            Self::TooHot => (
                "too_hot",
                Machines,
                "A machine is too hot",
                "It says which part, how hot it is, and its limit.",
            ),
            Self::MemoryShort => (
                "memory_short",
                Machines,
                "A machine has little memory left",
                "",
            ),
            Self::PageMoved => (
                "page_moved",
                Machines,
                "The web page moved",
                "Another machine serves it now.",
            ),
            Self::TurnEnded => ("turn_ended", Done, "An agent ended its turn", ""),
            Self::TaskDone => ("task_done", Done, "A task is finished", ""),
            Self::Received => (
                "received",
                Files,
                "A file arrived",
                "Also a paste from another machine.",
            ),
            Self::Sent => ("sent", Files, "A file was sent", ""),
            Self::Paste => (
                "paste",
                Files,
                "A paste can go on",
                "It was interrupted, and the rest can come now.",
            ),
            Self::Version => ("version", Files, "There is a new version of murmur", ""),
        }
    }

    pub fn as_str(self) -> &'static str {
        self.parts().0
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|news| news.as_str() == name)
    }

    pub fn group(self) -> SoundKind {
        self.parts().1
    }

    pub fn title(self) -> &'static str {
        self.parts().2
    }

    /// Empty if the title says all.
    pub fn about(self) -> &'static str {
        self.parts().3
    }

    /// Whether it ever shows a pop-up. The others only make a sound.
    pub fn has_popup(self) -> bool {
        !matches!(
            self,
            Self::Task
                | Self::Stopped
                | Self::Stuck
                | Self::Offline
                | Self::TurnEnded
                | Self::TaskDone
                | Self::Version
        )
    }

    pub fn has_sound(self) -> bool {
        !matches!(self, Self::PageMoved | Self::Sent | Self::Paste)
    }

    /// Which type a problem of this code is.
    pub fn of_problem(code: &str) -> Self {
        match code {
            "machine.disk_full" => Self::DiskFull,
            "machine.too_hot" => Self::TooHot,
            "machine.memory_short" => Self::MemoryShort,
            _ => Self::Problem,
        }
    }

    pub fn of_group(kind: SoundKind) -> impl Iterator<Item = Self> {
        Self::ALL
            .into_iter()
            .filter(move |news| news.group() == kind)
    }
}

impl fmt::Display for NewsKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl SoundSettings {
    /// The sound of one type: its own, or else the one of its group.
    pub fn of_news(&self, news: NewsKind) -> Option<Sound> {
        let own = self.types.get(&news).copied();
        own.unwrap_or_else(|| self.of(news.group()))
    }

    /// The sound of a call, which an older version may not name exactly.
    pub fn of_call(&self, call: &SoundCall) -> Option<Sound> {
        call.news
            .map_or_else(|| self.of(call.kind), |news| self.of_news(news))
    }

    pub fn pops_up(&self, news: NewsKind) -> bool {
        news.has_popup() && !self.hidden.contains(&news)
    }

    pub(super) fn set_sound(&mut self, news: NewsKind, sound: Option<Sound>) {
        match sound == self.of(news.group()) {
            true => self.types.remove(&news),
            false => self.types.insert(news, sound),
        };
    }

    pub(super) fn set_popup(&mut self, news: NewsKind, on: bool) {
        match on {
            true => self.hidden.remove(&news),
            false => self.hidden.insert(news),
        };
    }
}

/// Leaves out what only a later version knows.
pub(super) fn known_types<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<BTreeMap<NewsKind, Option<Sound>>, D::Error> {
    let all = BTreeMap::<String, serde_json::Value>::deserialize(from)?.into_iter();
    let read = |(news, sound): (String, serde_json::Value)| {
        let sound = serde_json::from_value(sound).ok()?;
        Some((NewsKind::from_name(&news)?, sound))
    };
    Ok(all.filter_map(read).collect())
}

pub(super) fn known_hidden<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<BTreeSet<NewsKind>, D::Error> {
    let all = Vec::<String>::deserialize(from)?;
    Ok(all
        .iter()
        .filter_map(|name| NewsKind::from_name(name))
        .collect())
}

#[cfg(test)]
mod tests;
