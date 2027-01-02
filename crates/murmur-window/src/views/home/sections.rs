//! What waits, in groups by who asks and what for, and the choice of a group, a room
//! and a machine. Claude's own questions come first: nothing goes on there before them.

use murmur_proto::{InboxItem, Waiting};

use crate::{
    app::App,
    icons,
    inbox::{self, Kind},
    theme::Tone,
    views::takeovers,
};

/// In the order in which they are shown.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Section {
    Claude,
    Permission,
    Between,
    People,
    Change,
    Murmur,
}

/// How a group looks and what it is about.
pub struct About {
    pub glyph: &'static str,
    pub tone: Tone,
    pub title: &'static str,
    /// In the choice.
    pub word: &'static str,
    pub about: &'static str,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::Claude,
        Self::Permission,
        Self::Between,
        Self::People,
        Self::Change,
        Self::Murmur,
    ];

    pub fn of(entry: &InboxItem) -> Self {
        match inbox::kind(entry) {
            Kind::Choice | Kind::Question => Self::Claude,
            Kind::Permission => Self::Permission,
            Kind::Approval => Self::Between,
            Kind::Other => match entry.what {
                Waiting::Versions { .. } | Waiting::Update { .. } | Waiting::Leaderless { .. } => {
                    Self::Murmur
                }
                Waiting::Wish { .. } | Waiting::Knock { .. } | Waiting::NetAnswer { .. } => {
                    Self::People
                }
                _ => Self::Change,
            },
        }
    }

    pub fn about(self) -> About {
        let (glyph, tone, title, word, about) = match self {
            Self::Claude => (
                icons::ROBOT,
                Tone::Agent,
                "Claude asks you",
                "Claude asks",
                "Questions of your agents. Choose an answer or write one.",
            ),
            Self::Permission => (
                icons::SHIELD_CHECK,
                Tone::Warn,
                "Permissions",
                "Permissions",
                "An agent wants to use a tool once. Without an answer, murmur denies it after \
                 10 minutes.",
            ),
            Self::Between => (
                icons::ARROWS_LEFT_RIGHT,
                Tone::Plain,
                "Between agents",
                "Between agents",
                "Messages from one agent to another. They go on only if you allow them.",
            ),
            Self::People => (
                icons::USER_CHECK,
                Tone::Plain,
                "From people",
                "People",
                "What another person asks you for. You decide.",
            ),
            Self::Change => (
                icons::CHECK_SQUARE,
                Tone::Plain,
                "Changes and tasks",
                "Changes",
                "What somebody wants to change, and tasks that need you.",
            ),
            Self::Murmur => (
                icons::GEAR,
                Tone::Plain,
                "From murmur",
                "murmur",
                "What murmur itself needs from you.",
            ),
        };
        About {
            glyph,
            tone,
            title,
            word,
            about,
        }
    }
}

/// All that the Inbox has: what stands still, and machines that take over.
pub fn all(app: &App) -> Vec<InboxItem> {
    let open = app.inbox.open();
    let mut all: Vec<_> = open.iter().cloned().collect();
    all.extend(takeovers::entries(app));
    // Inside of a group the order by urgency stays.
    all.sort_by_key(Section::of);
    all
}

/// On which machine it is, or nothing if it is about the whole room.
pub fn machine_of(entry: &InboxItem) -> Option<&str> {
    match &entry.what {
        Waiting::Approval { item }
        | Waiting::Question { item }
        | Waiting::Dialog { item }
        | Waiting::Answer { item } => Some(item.machine.as_str()),
        Waiting::Change { change } => Some(change.machine.as_str()),
        _ => None,
    }
}

/// One of the three choices.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Section,
    Room,
    Machine,
}

/// What the Human chose to see. Nothing stands for all.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Sieve {
    pub section: Option<Section>,
    pub room: Option<String>,
    pub machine: Option<String>,
}

impl Sieve {
    /// Whether something is shown, with one of the choices left out.
    pub fn fits(&self, entry: &InboxItem, but: Option<Part>) -> bool {
        let passes = |part, fits: bool| but == Some(part) || fits;
        let section = self.section.is_none_or(|one| one == Section::of(entry));
        let room = self.room.as_ref().is_none_or(|one| *one == entry.room);
        let machine = self.machine.as_deref();
        let machine = machine.is_none_or(|one| machine_of(entry) == Some(one));
        passes(Part::Section, section) && passes(Part::Room, room) && passes(Part::Machine, machine)
    }

    /// What is chosen and still there. A choice that nothing is left of ends by itself.
    pub fn sift(&mut self, all: &[InboxItem]) -> Vec<InboxItem> {
        let has = |is_it: &dyn Fn(&InboxItem) -> bool| all.iter().any(is_it);
        self.section
            .take_if(|one| !has(&|entry| Section::of(entry) == *one));
        self.room.take_if(|one| !has(&|entry| entry.room == *one));
        self.machine
            .take_if(|one| !has(&|entry| machine_of(entry) == Some(one.as_str())));
        let fits = |one: &Self| -> Vec<_> {
            let left = all.iter().filter(|entry| one.fits(entry, None));
            left.cloned().collect()
        };
        let left = fits(self);
        if !left.is_empty() || all.is_empty() {
            return left;
        }
        *self = Self::default();
        fits(self)
    }
}
