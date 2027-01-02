//! The three steps to the first answer of an agent, and what can be added after them. It is
//! worked out from the real state, and not from what somebody pressed. The window, the page
//! and the terminal show the same words, which are in `guide/words.rs` and `guide/states.rs`.

mod states;
mod words;

use murmur_core::{Address, Label, Policy, PolicySource};
use serde::{Deserialize, Serialize};

use crate::{Lack, MachineInfo, Status, room::is_false};

pub use states::{SETUP_LOG, SetupState, SetupWords};
pub use words::{ADD_OPEN, ASK, AUTO, CREATE, INSTALL, INSTALL_WINDOWS, JOIN, LOG_IN, START};

/// How the title reads everywhere.
pub const GUIDE: &str = "Set up your room";

/// The agents that can share work: one that leads and one that works.
const ENOUGH: usize = 2;

/// Settings keep its number, so new ones go to the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Room,
    Machines,
    Agents,
    Roles,
    Passing,
    Talk,
    Keys,
    Phone,
    Pin,
    Tasks,
    Colleague,
    Net,
}

impl Step {
    /// In the order in which they are shown.
    pub const ALL: [Self; 12] = [
        Self::Net,
        Self::Room,
        Self::Talk,
        Self::Machines,
        Self::Agents,
        Self::Roles,
        Self::Passing,
        Self::Keys,
        Self::Phone,
        Self::Pin,
        Self::Tasks,
        Self::Colleague,
    ];

    /// The numbered ones, which nobody can leave out.
    pub const FIRST: [Self; 3] = [Self::Net, Self::Room, Self::Talk];

    /// What a person who works with several agents needs, and others do not.
    const TEAM: [Self; 4] = [Self::Machines, Self::Agents, Self::Roles, Self::Passing];

    /// Those below the numbered ones.
    pub fn is_extra(self) -> bool {
        !Self::FIRST.contains(&self)
    }

    /// How it is called everywhere.
    pub fn title(self) -> &'static str {
        words::about(self).0
    }

    /// Whether the Human can leave it out.
    pub fn can_skip(self) -> bool {
        self.is_extra()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideMark {
    Done,
    /// The first one that is left.
    Now,
    Later,
    /// Nothing depends on it.
    Optional,
    Skipped,
}

impl GuideMark {
    pub fn word(self) -> &'static str {
        match self {
            Self::Done => "Done",
            Self::Now => "Now",
            Self::Later => "Later",
            Self::Optional => "Optional",
            Self::Skipped => "Skipped",
        }
    }

    pub fn is_open(self) -> bool {
        !matches!(self, Self::Done | Self::Skipped)
    }
}

/// What the daemon knows about it, besides the rest of `Status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuideFacts {
    /// An agent answered the Human, or wrote to another agent.
    pub talked: bool,
    /// The Human does not want to see the list in the Inbox.
    pub hidden: bool,
    #[serde(deserialize_with = "crate::facts::readable")]
    pub skipped: Vec<Step>,
    /// How this machine is on its net. `None` from an older version.
    #[serde(
        deserialize_with = "crate::facts::readable",
        skip_serializing_if = "Option::is_none"
    )]
    pub net: Option<SetupState>,
    /// What Tailscale calls the net.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_name: Option<String>,
    /// Without a room: machines of the Human that were found, and can let this one in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<Label>,
    /// Without a room: whether murmur looked for them already.
    #[serde(skip_serializing_if = "is_false")]
    pub looked: bool,
}

/// What a machine has for agents and for the Human.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tools {
    pub claude: ClaudeThere,
    /// Whether the shortcuts are set. `None` where there can be none.
    #[serde(default)]
    pub keys: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeThere {
    Missing,
    /// Claude Code is there and does not know /murmur.
    NoPlugin,
    Ready,
}

/// One line about how to do a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuideLine {
    pub text: String,
    /// What to type, for a button that copies it.
    pub copy: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuideStep {
    pub step: Step,
    pub mark: GuideMark,
    /// The word of the mark.
    pub word: &'static str,
    pub title: &'static str,
    /// Why it matters.
    pub why: &'static str,
    /// How it is now.
    pub state: String,
    pub lines: Vec<GuideLine>,
    /// The main button, if there is something to press.
    pub action: Option<&'static str>,
    /// Another way to do it, as a second button beside the main one.
    pub other: Option<&'static str>,
    pub can_skip: bool,
    pub is_extra: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Guide {
    pub steps: Vec<GuideStep>,
    /// The three steps are done.
    pub is_ready: bool,
    pub hidden: bool,
    /// For the Inbox, once the room works and something is left that was not skipped.
    pub quiet: Option<String>,
}

impl Guide {
    /// `None` from a daemon that does not know of it. Without a room there are only the
    /// three steps, since nothing can be added to none.
    pub fn of(status: &Status) -> Option<Self> {
        let facts = status.guide.as_ref()?;
        let done = |step| is_done(status, facts, step);
        let skipped = |step: Step| step.can_skip() && facts.skipped.contains(&step);
        let left = |step: &Step| !done(*step) && !skipped(*step);
        let now = Step::ALL
            .into_iter()
            .find(|step| !step.is_extra() && left(step));
        let mark = |step: Step| match step {
            _ if done(step) => GuideMark::Done,
            _ if skipped(step) => GuideMark::Skipped,
            _ if step.is_extra() => GuideMark::Optional,
            _ if now == Some(step) => GuideMark::Now,
            _ => GuideMark::Later,
        };
        let has_room = status.room.is_some();
        let steps: Vec<_> = Step::ALL
            .into_iter()
            .filter(|step| has_room || !step.is_extra())
            .map(|step| words::step(status, step, mark(step)))
            .collect();
        let is_ready = Step::FIRST.into_iter().all(done);
        let quiet = Step::TEAM.into_iter().find(left);
        let quiet = quiet.filter(|_| is_ready && !facts.hidden);
        Some(Self {
            is_ready,
            hidden: facts.hidden,
            quiet: quiet.map(|step| format!("Your room works. Not set up yet: {}.", step.title())),
            steps,
        })
    }

    /// Whether the Inbox shows the list.
    pub fn is_on_home(&self) -> bool {
        !self.is_ready && !self.hidden
    }

    /// The first step that is left.
    pub fn now(&self) -> Option<&GuideStep> {
        self.steps.iter().find(|step| step.mark == GuideMark::Now)
    }

    /// How far it is, such as "2 of 6 done".
    pub fn progress(&self) -> String {
        let numbered = self.steps.iter().filter(|step| !step.is_extra);
        let left = numbered.clone().filter(|step| step.mark.is_open()).count();
        let all = numbered.count();
        format!("{} of {all} done", all - left)
    }
}

/// The machines of this Human.
fn own(status: &Status) -> impl Iterator<Item = &MachineInfo> {
    status.machines.iter().filter(|machine| !machine.is_foreign)
}

fn agents(status: &Status) -> usize {
    let there = own(status).map(|machine| machine.agents.len()).sum();
    status.settings.agents.len().max(there)
}

/// Agents that do tasks and do not lead.
fn workers(status: &Status) -> Vec<&Address> {
    let all = status.settings.agents.iter().map(|one| &one.agent);
    all.filter(|agent| status.lead.as_ref() != Some(*agent))
        .collect()
}

/// What the Human chose for messages between agents, if they chose.
fn chosen(status: &Status) -> Option<Policy> {
    let machines = own(status).filter_map(|machine| machine.facts.as_ref()?.policy);
    let agents = own(status).flat_map(|machine| &machine.agents);
    let set = machines.chain(agents.map(|agent| agent.policy));
    let mut set = set.filter(|set| set.source != PolicySource::Default);
    let room = status.settings.approval;
    room.or_else(|| set.next().map(|set| set.policy))
}

/// Machines whose shortcuts could be set, and are not.
fn without_keys(status: &Status) -> impl Iterator<Item = &MachineInfo> {
    let tools = |machine: &MachineInfo| machine.facts.as_ref()?.tools?.keys;
    own(status).filter(move |machine| tools(machine) == Some(false))
}

fn is_done(status: &Status, facts: &GuideFacts, step: Step) -> bool {
    let lacks = &status.settings.lacks;
    match step {
        // Once an agent answered, a net that is away is a problem and no step.
        Step::Net => facts.talked || facts.net.is_none_or(SetupState::is_on_net),
        Step::Room => status.room.is_some(),
        Step::Machines => own(status).count() > 1,
        // Agents of colleagues can be the others.
        Step::Agents => {
            let all: usize = status.machines.iter().map(|one| one.agents.len()).sum();
            agents(status) > 0 && agents(status).max(all) >= ENOUGH
        }
        Step::Roles => {
            status.lead.is_some() && !lacks.contains(&Lack::Lead) && !lacks.contains(&Lack::Worker)
        }
        Step::Passing => chosen(status).is_some(),
        Step::Talk => facts.talked && status.room.is_some(),
        Step::Keys => {
            let mut tools = own(status).filter_map(|machine| machine.facts.as_ref()?.tools?.keys);
            tools.any(|set| set) && without_keys(status).next().is_none()
        }
        Step::Phone => !status.phones.is_empty(),
        Step::Pin => status.pin_set,
        Step::Tasks => status.plane.is_some(),
        Step::Colleague => status.humans.len() > 1,
    }
}

#[cfg(test)]
mod tests;
