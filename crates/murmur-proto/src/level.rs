//! How strictly murmur checks the work in one project of Plane. The Human chooses a
//! level, or each check on its own. It belongs to the room, so it is the same on all
//! machines.

use serde::{Deserialize, Serialize};

use crate::{Finisher, PlaneId, REVIEW_ROUNDS, RoomSettings};

/// What the Human set for one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub preset: Preset,
    /// Those that are on. Only for `Preset::Own`, since the others name their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Check>,
}

/// Projects that nobody said anything about. They were there before the levels.
impl Default for Level {
    fn default() -> Self {
        Self::of(Preset::Light)
    }
}

/// Which checks go together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// Agents work free of all this. Its tasks are shown as Plane has them.
    Off,
    Light,
    Normal,
    Strict,
    /// The Human chose each check.
    Own,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// A task says why and "done when" before anybody begins it.
    Ready,
    /// It waits for the tasks that come before it.
    Order,
    /// Another agent reviews it.
    Review,
    /// The reviewer says what it tried, for each point.
    Proof,
    /// The program that checks the project has to pass.
    Program,
    /// Risky work needs the Human's yes first.
    Careful,
    /// The Human finishes every task.
    YouFinish,
    /// Whoever says nothing about a task is reminded, and stuck work is shown.
    Reminders,
}

impl Preset {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Light,
        Self::Normal,
        Self::Strict,
        Self::Own,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Light => "Light",
            Self::Normal => "Normal",
            Self::Strict => "Strict",
            Self::Own => "Own choice",
        }
    }

    /// What it is for, in one sentence.
    pub fn about(self) -> &'static str {
        match self {
            Self::Off => "Agents work freely. murmur asks nothing of them and moves no task.",
            Self::Light => "For small things. Another agent looks at each result.",
            Self::Normal => "For most work. The reviewer tries each point and says what it saw.",
            Self::Strict => "For money and private data. You allow and finish each task.",
            Self::Own => "You chose each check.",
        }
    }

    fn checks(self) -> &'static [Check] {
        use Check::{Careful, Order, Program, Proof, Ready, Reminders, Review, YouFinish};
        match self {
            Self::Off | Self::Own => &[],
            Self::Light => &[Ready, Order, Review, Careful, Reminders],
            Self::Normal => &[Ready, Order, Review, Proof, Program, Careful, Reminders],
            Self::Strict => &[
                Ready, Order, Review, Proof, Program, Careful, YouFinish, Reminders,
            ],
        }
    }
}

impl Check {
    pub const ALL: [Self; 8] = [
        Self::Ready,
        Self::Order,
        Self::Review,
        Self::Proof,
        Self::Program,
        Self::Careful,
        Self::YouFinish,
        Self::Reminders,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::Ready => "Ready before the start",
            Self::Order => "Order of tasks",
            Self::Review => "Review by another agent",
            Self::Proof => "Proof for each point",
            Self::Program => "Program check",
            Self::Careful => "Ask before risky work",
            Self::YouFinish => "You finish every task",
            Self::Reminders => "Reminders for stuck work",
        }
    }
}

impl Level {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn of(preset: Preset) -> Self {
        Self {
            preset,
            checks: Vec::new(),
        }
    }

    /// The checks that are on, in one order and each once.
    pub fn on(&self) -> Vec<Check> {
        let on = match self.preset {
            Preset::Own => self.checks.as_slice(),
            other => other.checks(),
        };
        let all = Check::ALL.into_iter();
        all.filter(|check| on.contains(check)).collect()
    }

    /// Such as "Strict", or the checks of an own choice.
    pub fn words(&self) -> String {
        let on = self.on();
        match self.preset {
            Preset::Own if on.is_empty() => "none".into(),
            Preset::Own => {
                let words: Vec<_> = on.into_iter().map(Check::word).collect();
                words.join(", ")
            }
            preset => preset.word().into(),
        }
    }

    /// In the one form that entries hold.
    #[must_use]
    pub fn tidy(self) -> Self {
        Self {
            checks: match self.preset {
                Preset::Own => self.on(),
                _ => Vec::new(),
            },
            ..self
        }
    }

    /// The same with one check on or off, which makes it the Human's own choice.
    #[must_use]
    pub fn with(&self, check: Check, on: bool) -> Self {
        let mut checks = self.on();
        checks.retain(|one| *one != check);
        checks.extend(on.then_some(check));
        let preset = Preset::Own;
        Self { preset, checks }.tidy()
    }

    /// In Strict each task is risky work.
    pub fn is_all_careful(&self) -> bool {
        self.preset == Preset::Strict
    }

    /// Whether murmur then checks less than with `before`. That is for the Human only.
    pub fn is_looser_than(&self, before: &Self) -> bool {
        let on = self.on();
        before.on().iter().any(|check| !on.contains(check))
            || (before.is_all_careful() && !self.is_all_careful())
    }
}

/// What murmur makes sure of in a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowRules {
    pub preset: Preset,
    /// Every check there is, on or off.
    pub checks: Vec<FlowCheck>,
    /// The lead may begin what somebody else wrote, without the Human.
    pub lead_begins: bool,
    /// After so many returns only the Human finishes a task.
    pub most_rounds: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowCheck {
    pub check: Check,
    pub on: bool,
}

impl Default for FlowRules {
    fn default() -> Self {
        Self::new(&Level::default(), Finisher::Reviewer, false)
    }
}

impl FlowRules {
    pub fn has(&self, check: Check) -> bool {
        self.checks.iter().any(|one| one.check == check && one.on)
    }

    /// Agents are free of all of it here.
    pub fn is_off(&self) -> bool {
        self.preset == Preset::Off
    }

    /// See `Level::is_all_careful`.
    pub fn is_all_careful(&self) -> bool {
        self.preset == Preset::Strict
    }

    /// The level of a project, with what the room says for all of them. Where agents
    /// are free, the room asks nothing either.
    pub fn new(level: &Level, finisher: Finisher, lead_begins: bool) -> Self {
        let on = level.on();
        let is_off = level.preset == Preset::Off;
        let checks = Check::ALL.into_iter().map(|check| FlowCheck {
            check,
            on: on.contains(&check)
                || (check == Check::YouFinish && finisher == Finisher::Human && !is_off),
        });
        Self {
            preset: level.preset,
            checks: checks.collect(),
            lead_begins: lead_begins || is_off,
            most_rounds: REVIEW_ROUNDS,
        }
    }
}

impl RoomSettings {
    /// What counts in the project with this key.
    pub fn rules_of(&self, key: &str) -> FlowRules {
        let project = self.projects.iter().find(|one| one.key == key);
        let level = project.map(|one| one.level.clone()).unwrap_or_default();
        FlowRules::new(&level, self.finisher, self.lead_begins)
    }

    /// Whether agents work free of tasks in it.
    pub fn is_free(&self, key: &str) -> bool {
        self.rules_of(key).is_off()
    }

    /// Whether tasks are on, and at least one project is not free of them.
    pub fn has_checks(&self) -> bool {
        let mut projects = self.projects.iter();
        self.tasks
            && (self.projects.is_empty() || projects.any(|one| one.level.preset != Preset::Off))
    }
}

/// Answers `TaskAsk::Levels`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectLevels {
    /// By key.
    pub projects: Vec<ProjectLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectLevel {
    pub id: PlaneId,
    /// Such as SHOP.
    pub project: String,
    pub name: String,
    pub level: Level,
    /// What follows from it, with every check on or off.
    pub rules: FlowRules,
    /// What agents run before they finish a task, with the check `program`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
}
