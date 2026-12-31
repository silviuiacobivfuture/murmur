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
        Delivery::Expired => look(icons::HOURGLASS, "Expired", Tone::Bad),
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
        Delivery::Expired => "It could not be delivered in time. Send it again",
    }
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

/// The same with what is known of its last turn. After an error it waits for somebody.
pub fn agent_of(machine: &MachineInfo, one: &AgentInfo) -> Look {
    let turns = machine.facts.as_ref().map(|facts| &facts.turns);
    let last = turns.and_then(|turns| turns.get(&one.name));
    let has_failed = last.is_some_and(|last| matches!(last.end, TurnEnd::Error { .. }));
    if machine.online && one.status == AgentStatus::Idle && has_failed {
        return look(icons::WARNING, "Stopped by an error", Tone::Warn);
    }
    agent(one.status, machine.online)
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
