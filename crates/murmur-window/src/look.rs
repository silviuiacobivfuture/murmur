//! One icon, word and tone for every state, used everywhere it is shown.

use std::borrow::Cow;

use murmur_core::{Line, Policy};
use murmur_proto::{AgentInfo, AgentStatus, Attachment, Delivery, Hold, MachineInfo, TurnEnd};

use crate::{
    icons,
    theme::{Actor, Tone},
};

pub struct Look {
    pub icon: &'static str,
    pub word: Cow<'static, str>,
    pub tone: Tone,
}

const fn look(icon: &'static str, word: &'static str, tone: Tone) -> Look {
    Look {
        icon,
        word: Cow::Borrowed(word),
        tone,
    }
}

pub fn delivery(state: Delivery) -> Look {
    match state {
        Delivery::Queued => look(icons::CLOCK, "Queued", Tone::Plain),
        Delivery::Received => look(icons::TRAY, "Received", Tone::Accent),
        Delivery::Ready => look(icons::PAPER_PLANE_RIGHT, "Waking agent", Tone::Accent),
        Delivery::AwaitingApproval => look(icons::HAND_PALM, "Awaiting approval", Tone::Warn),
        Delivery::Delivered => look(icons::CHECKS, "Delivered", Tone::Plain),
        Delivery::Rejected => look(icons::PROHIBIT, "Rejected", Tone::Bad),
        Delivery::Expired => look(icons::WARNING_CIRCLE, "Not delivered in time", Tone::Bad),
    }
}

pub const ABOUT_TAKEN: &str = "The agent did not get it";

/// A message that nobody denied: its agent was gone first.
pub const ABOUT_REMOVED: &str = "The agent was removed before it got this.";

/// A message that the Human took back.
pub fn taken() -> Look {
    look(icons::ARROW_BEND_UP_LEFT, "Taken back", Tone::Plain)
}

/// One that an agent answered.
pub fn answered() -> Look {
    look(icons::ARROW_BEND_UP_LEFT, "Answered", Tone::Plain)
}

/// How a message to a subagent fares, and what that means. It can end first.
pub fn aside(state: Delivery) -> (Look, &'static str) {
    match state {
        Delivery::Delivered => (
            look(icons::CHECKS, "Delivered", Tone::Plain),
            "The subagent has it",
        ),
        Delivery::Rejected => (
            look(icons::PROHIBIT, "Not possible there", Tone::Bad),
            "This needs a newer murmur on its machine.",
        ),
        Delivery::Expired => (
            look(
                icons::WARNING_CIRCLE,
                "It ended before this arrived",
                Tone::Bad,
            ),
            "Its agent can still pass it on.",
        ),
        _ => (
            look(icons::HOURGLASS, "Waits for its next tool use", Tone::Plain),
            "A subagent reads a message when it has used a tool.",
        ),
    }
}

/// What a message waits for that is not under way, and what that means.
pub fn hold(hold: Hold) -> (Look, &'static str) {
    match hold {
        Hold::Claude => (
            look(
                icons::CIRCLE_DASHED,
                "Waits until Claude is opened",
                Tone::Plain,
            ),
            "Its Claude is closed. It gets this when that Claude is opened again",
        ),
        Hold::Machine => (
            look(icons::WIFI_SLASH, "Waits for its machine", Tone::Plain),
            "Its machine cannot be reached now. The agent gets this when it is back",
        ),
    }
}

/// Machines with different versions do not work together.
pub fn versions(machine: &str, target: &str) -> (Look, &'static str) {
    (
        Look {
            icon: icons::ARROWS_CLOCKWISE,
            word: format!("Waits until {machine} has {target}").into(),
            tone: Tone::Agent,
        },
        "Machines with different versions of murmur do not work together. It goes out after the \
         update",
    )
}

/// The icon of somebody who wrote or did something.
pub fn actor(actor: Actor) -> &'static str {
    match actor {
        Actor::Human => icons::USER,
        Actor::Agent => icons::ROBOT,
        Actor::Peer => icons::CHAT_TEXT,
        Actor::Guest => icons::USERS_THREE,
        Actor::Subagent => icons::TREE_STRUCTURE,
        Actor::Tool => icons::WRENCH,
    }
}

pub fn explain_delivery(state: Delivery) -> &'static str {
    match state {
        Delivery::Queued => "Waiting for the other machine to be reachable",
        Delivery::Received => "On the other machine, held for the agent's next turn",
        Delivery::Ready => "On the other machine, about to be delivered",
        Delivery::AwaitingApproval => "Waiting for somebody to allow it on the other machine",
        Delivery::Delivered => "The agent has it",
        Delivery::Rejected => "Denied, or blocked by the agent's receive policy",
        Delivery::Expired => "Its agent could not be reached for too long",
    }
}

/// How an agent is now. One that stopped does not look as if it was idle.
pub fn agent_of(machine: &MachineInfo, one: &AgentInfo) -> Look {
    match stopped(machine, one) {
        Some(stopped) => stopped.look,
        None => agent(one.status, machine.online),
    }
}

/// An agent whose last turn did not end well.
pub struct Stopped {
    pub look: Look,
    /// What helps.
    pub about: &'static str,
    /// In Unix milliseconds.
    pub at: u64,
}

/// Until it works again.
pub fn stopped(machine: &MachineInfo, agent: &AgentInfo) -> Option<Stopped> {
    if !machine.online || agent.status != AgentStatus::Idle {
        return None;
    }
    let last = machine.facts.as_ref()?.turns.get(&agent.name)?;
    let kind = match &last.end {
        TurnEnd::Interrupted => {
            return Some(Stopped {
                look: look(icons::WARNING, "Interrupted", Tone::Warn),
                about: "Somebody stopped it. Write to it to go on.",
                at: last.at,
            });
        }
        TurnEnd::Error { kind } => kind.as_str(),
        TurnEnd::Later | TurnEnd::Silent => return None,
    };
    // As Claude Code names them.
    let (word, about) = match kind {
        "rate_limit" => (
            "limit reached".into(),
            "Claude has used up what your plan allows for now. When the limit ends, write to it to \
             go on.",
        ),
        "billing_error" => (
            "billing".into(),
            "Claude could not be paid. Look at your plan, then write to it to go on.",
        ),
        "authentication_failed" => (
            "signed out".into(),
            "Sign in with /login in its terminal, then write to it to go on.",
        ),
        "server_error" => (
            "error at Claude".into(),
            "This usually passes. Write to it to go on.",
        ),
        "max_output_tokens" => (
            "answer too long".into(),
            "Write to it to go on in smaller steps.",
        ),
        kind => (
            match crate::text::one_line(kind, 40).replace('_', " ") {
                word if word.is_empty() => "an error".into(),
                word => word,
            },
            "Write to it to go on.",
        ),
    };
    Some(Stopped {
        look: Look {
            icon: icons::WARNING_CIRCLE,
            word: format!("Stopped: {word}").into(),
            tone: Tone::Bad,
        },
        about,
        at: last.at,
    })
}

/// An agent on an unreachable machine is never shown as online.
pub fn agent(status: AgentStatus, machine_online: bool) -> Look {
    match (machine_online, status) {
        (false, _) => look(icons::WIFI_SLASH, "Unreachable", Tone::Plain),
        (true, AgentStatus::Working) => look(icons::LIGHTNING, "Working", Tone::Agent),
        (true, AgentStatus::Idle) => look(icons::CHECK_CIRCLE, "Idle", Tone::Good),
        (true, AgentStatus::Offline) => look(icons::CIRCLE_DASHED, "Offline", Tone::Plain),
    }
}

pub fn policy(policy: Policy) -> Look {
    match policy {
        Policy::Ask => look(icons::HAND_PALM, "Ask", Tone::Plain),
        Policy::Auto => look(icons::CHECK, "Auto", Tone::Plain),
        Policy::Inbox => look(icons::TRAY, "Inbox", Tone::Plain),
        Policy::Block => look(icons::PROHIBIT, "Block", Tone::Plain),
    }
}

pub fn explain_policy(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => "You approve each message from another agent before it is delivered.",
        Policy::Auto => "Messages are delivered and wake the agent immediately.",
        Policy::Inbox => "Messages wait for the agent's next turn and never wake it.",
        Policy::Block => "Messages are rejected and the sender is told.",
    }
}

pub fn source(because: Line) -> &'static str {
    match because {
        Line::Agent => "set for this agent",
        Line::Room => "set for the room",
        Line::Machine => "set for its machine",
        Line::Default | Line::Kept => "the default",
    }
}

pub fn attachment(file: &Attachment) -> String {
    format!(
        "{}, {}",
        crate::text::one_line(&file.name, 80),
        crate::text::size(file.size)
    )
}

/// What being the lead means.
pub const LEAD: &str = "It leads the work of this room: it splits larger tasks and \
                                gathers the results. It cannot approve anything for you.";
