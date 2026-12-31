//! Who may ask for what. The one table that the daemon's guard reads: every
//! request has a line, or this does not compile. `tests/rules.rs` holds a copy
//! in words, so nobody loosens a line without noticing.

use crate::{
    AppAsk, ArrangeAsk, ChangeAsk, ContextAsk, ControlAsk, DefaultsAsk, DialogReply, LocalAsk,
    MessageAsk, Passage, PlaneAsk, Request, RoomAsk, RouteAsk, Sender, SshAsk, StartAsk,
    SubagentAsk, TaskAsk, UpdateAsk,
};

/// What a client has to show first, in a room that has a PIN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// Anybody may ask, agents and hooks too.
    Nothing,
    /// Its handler checks a password, a PIN or a code in it, or the connection.
    Proof,
    /// The PIN, or the page. It is the Human's.
    Pin,
    /// It loosens something, or would. Only by a yes to a request, see
    /// `Change`. Until then nothing changes, whoever asks.
    Human,
}

/// All that is to know about a request before it is carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub needs: Needs,
    /// What happens if it is about a machine with another version of murmur. For
    /// what only concerns this machine it says `Passes`.
    pub passage: Passage,
    /// It manages the room itself. The page may ask for it only if the page has
    /// a PIN, or is open on the machine that serves it.
    pub manages: bool,
}

const fn rule(needs: Needs) -> Rule {
    Rule {
        needs,
        passage: Passage::Passes,
        manages: false,
    }
}

const OPEN: Rule = rule(Needs::Nothing);
const PIN: Rule = rule(Needs::Pin);
const HUMAN: Rule = rule(Needs::Human);

impl Rule {
    const fn waits(self) -> Self {
        Self {
            passage: Passage::Waits,
            ..self
        }
    }

    const fn refused(self) -> Self {
        Self {
            passage: Passage::Refused,
            ..self
        }
    }

    const fn manages(self) -> Self {
        Self {
            manages: true,
            ..self
        }
    }
}

impl Request {
    pub fn rule(&self) -> Rule {
        match self {
            Self::Status
            | Self::Select { .. }
            | Self::Subscribe
            | Self::Nets
            | Self::FindRooms
            | Self::DisableAgent { .. }
            | Self::FindAgent { .. }
            | Self::AgentOffline { .. }
            | Self::AskUser { .. }
            | Self::Turn { .. }
            | Self::Subagent { .. }
            | Self::UpdateEnded { .. }
            | Self::Launch { .. }
            | Self::Launched { .. }
            | Self::Receive { .. }
            | Self::Wait { .. }
            | Self::Received
            | Self::CopyText { .. }
            | Self::CopyFiles { .. }
            | Self::AddFiles { .. }
            | Self::ContinuePaste
            | Self::ForgetPaste
            | Self::SaveFile { .. }
            | Self::Preview { .. }
            | Self::Storage
            | Self::SetFastSending { .. }
            | Self::History { .. }
            | Self::Handover { .. }
            | Self::OpenDialog { .. }
            | Self::DialogDone { .. }
            | Self::Inbox
            | Self::MarkRead { .. }
            | Self::Transcript { .. } => OPEN,
            Self::Paste { .. } => OPEN.refused(),

            Self::CreateRoom { .. } | Self::Join { .. } | Self::AcceptInvitation { .. } => {
                rule(Needs::Proof).manages()
            }
            Self::ChangeNets { .. }
            | Self::SetPin { .. }
            | Self::ResetPin { .. }
            | Self::Unlock { .. }
            // Only the page may ask.
            | Self::PhonePasses { .. } => rule(Needs::Proof),
            Self::ChangePassword { .. } | Self::Leave => PIN.manages(),

            Self::Send {
                from: Sender::User, ..
            } => PIN.waits(),
            Self::Send { .. } => OPEN.waits(),
            // Saying no is always possible. A note is a message in the Human's
            // name, also when it goes with a no.
            // That note waits, and the no does not.
            Self::Decide { allow, note, .. } => match (allow, note.trim().is_empty()) {
                (true, _) => PIN.waits(),
                (false, false) => PIN,
                (false, true) => OPEN,
            },
            Self::AnswerDialog { reply, .. } => match reply {
                DialogReply::Allow(false) => OPEN,
                _ => PIN.waits(),
            },
            Self::AnswerRole { allow: false, .. } => OPEN,
            Self::AnswerRole { .. } | Self::AskRole { .. } | Self::RestartAgent { .. } => {
                PIN.refused()
            }
            // They can hold secrets, or say much about the Human.
            Self::Work(_) | Self::Block(_) | Self::Machine(_) => PIN.refused(),

            Self::DismissAgent { .. }
            | Self::Update { .. }
            | Self::RenameMachine { .. }
            | Self::RemoveMachine { .. }
            | Self::SetLimits { .. }
            | Self::SetFileLimits { .. }
            | Self::SetPopups { .. }
            | Self::Invite { .. }
            | Self::CancelInvitation { .. }
            | Self::NameHuman { .. }
            | Self::RemoveHuman { .. }
            | Self::SetWeb { .. }
            | Self::PairPhone
            | Self::RevokePhone { .. }
            | Self::CancelRole { .. }
            | Self::SetMainOrder { .. }
            | Self::WaitForLead
            | Self::AllowStart { .. } => PIN,

            Self::SetPolicy { .. } => HUMAN,
            Self::SetLead { .. } | Self::StartLead { .. } => HUMAN.refused(),
            // Its settings end with the move.
            Self::EnableAgent { switch: true, .. } => HUMAN,
            Self::EnableAgent { .. } => OPEN,

            Self::Room(ask) => ask.rule(),
            Self::Change(ask) => ask.rule(),
            Self::Task(ask) => ask.rule(),
            Self::Plane(ask) => ask.rule(),
            Self::Arrange(ask) => ask.rule(),
            Self::Updates(ask) => ask.rule(),
            Self::Defaults(ask) => ask.rule(),
            Self::Route(ask) => ask.rule(),
            Self::Context(ask) => ask.rule(),
            Self::App(ask) => ask.rule(),
            Self::Subagents(ask) => ask.rule(),
            Self::Messages(ask) => ask.rule(),
            // As saving a file, or not.
            Self::Transfers(_) => OPEN,
            Self::Start(ask) => ask.rule(),
            Self::Ssh(ask) => ask.rule(),
            Self::Control(ask) => ask.rule(),
            Self::Local(ask) => ask.rule(),
        }
    }
}

impl RoomAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Change { .. }
            | Self::UseTemplate { .. }
            | Self::Why { .. }
            | Self::Templates
            | Self::SaveTemplate { .. }
            | Self::DeleteTemplate { .. } => OPEN,
        }
    }
}

impl ChangeAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Ask { .. } | Self::Preview { .. } | Self::Answer { allow: false, .. } => OPEN,
            // The yes itself. The daemon also refuses it without a PIN in the
            // room, if the outcome loosens something.
            Self::Answer { allow: true, .. } => PIN,
        }
    }
}

impl TaskAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::List { .. } | Self::Show { .. } | Self::Refresh | Self::Flow { .. } => OPEN,
            Self::Act {
                from: Sender::User, ..
            } => PIN.waits(),
            // What an agent may do to a task is in `TaskAct::allowed`.
            Self::Act { .. } => OPEN.waits(),
        }
    }
}

impl PlaneAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Check { .. } | Self::Connect { .. } | Self::Disconnect | Self::Projects => PIN,
        }
    }
}

impl ArrangeAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::RenameRoom { .. } => PIN.manages(),
            Self::RenameAgent { .. } => PIN.waits(),
            // It names Claudes that never had to do with murmur.
            Self::RemoveConversation { .. } | Self::FindClaudes | Self::MoveAgent { .. } => PIN,
            // Only what a list shows.
            Self::SetGuide { .. } => OPEN,
        }
    }
}

impl DefaultsAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Show => OPEN,
            Self::Password { .. } | Self::Pin { .. } => rule(Needs::Proof).manages(),
        }
    }
}

impl RouteAsk {
    fn rule(&self) -> Rule {
        match self {
            // Sending is a request of its own, with the PIN of that room.
            Self::Find { .. } | Self::Show => OPEN,
            Self::Set { .. } => PIN,
        }
    }
}

impl ContextAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Show { .. }
            | Self::AsRead { .. }
            | Self::Proposals
            // It ends only what somebody with the PIN began.
            | Self::StopHelp { .. }
            | Self::Seen { .. } => OPEN,
            // From an agent both only leave a proposal.
            Self::Set {
                from: Sender::Agent(_),
                ..
            }
            | Self::Propose {
                from: Sender::Agent(_),
                ..
            } => OPEN,
            // A no is always possible. A note is in the Human's name.
            Self::Refuse { note, .. } if note.trim().is_empty() => OPEN,
            Self::Set { .. }
            | Self::Propose { .. }
            | Self::Back { .. }
            | Self::Accept { .. }
            | Self::Refuse { .. }
            | Self::Withdraw { .. }
            | Self::Share { .. }
            | Self::Subagents { .. }
            // It costs something, and can read a folder.
            | Self::Help(_) => PIN,
        }
    }
}

impl AppAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Set { .. } => PIN,
        }
    }
}

impl SubagentAsk {
    fn rule(&self) -> Rule {
        match self {
            // As a message of the Human to the agent.
            Self::Tell { .. } => PIN.waits(),
            Self::Take { .. } | Self::Stop { .. } => OPEN,
        }
    }
}

impl MessageAsk {
    fn rule(&self) -> Rule {
        match self {
            // What the Human wrote is not for a program to stop.
            Self::TakeBack { .. } => PIN,
            // As any message of the Human.
            Self::Again { .. } => PIN.waits(),
        }
    }
}

impl StartAsk {
    fn rule(&self) -> Rule {
        match self {
            // The machine that has to allow it checks the PIN in it.
            Self::Allow { .. } => rule(Needs::Proof).refused(),
            // The daemon wants to see the PIN itself for these. The page alone is
            // not enough, nor is a room without a PIN.
            Self::Look { .. }
            | Self::Browse { .. }
            | Self::New { .. }
            | Self::Again { .. }
            | Self::Show { .. }
            | Self::Stop { .. }
            | Self::Answer { .. } => PIN.refused(),
            // It starts nothing.
            Self::Wish { .. } => OPEN.refused(),
            // By programs that murmur started, which know no PIN. All they can get is
            // what the Human allowed before.
            Self::Desktop { .. } | Self::Opened { .. } | Self::Take { .. } | Self::Ran { .. } => {
                OPEN
            }
        }
    }
}

impl SshAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Look { .. } | Self::Result { .. } => OPEN.refused(),
            // It only takes something away.
            Self::Close { .. } | Self::Allow { allowed: false, .. } => OPEN.refused(),
            // The other machine wants to see the PIN as well.
            Self::Connect { .. } | Self::Allow { .. } | Self::Window { .. } => PIN.refused(),
        }
    }
}

impl ControlAsk {
    fn rule(&self) -> Rule {
        match self {
            // As what machines tell about themselves. Only what the Human began can stay.
            Self::Look { .. } | Self::Keep { .. } => PIN.refused(),
            // The other machine wants to see the PIN as well.
            Self::Do { .. } | Self::Bring { .. } | Self::Allow { allowed: true, .. } => {
                PIN.refused().manages()
            }
            Self::Permit { allowed: true, .. } => PIN.refused().manages(),
            Self::Allow { allowed: false, .. } | Self::Permit { allowed: false, .. } => {
                OPEN.refused()
            }
            Self::Permits => PIN,
            // It opens nothing.
            Self::NotNow => OPEN,
            Self::Waiting => OPEN,
            Self::TakeBack { .. } => PIN,
        }
    }
}

impl LocalAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Look | Self::Check => OPEN,
            Self::Cursor { .. }
            | Self::Terminal { .. }
            | Self::InstallKeys { .. }
            | Self::RemoveKeys
            | Self::TestKeys { .. }
            | Self::Repair
            | Self::Restart
            | Self::Rollback => PIN.manages(),
        }
    }
}

impl UpdateAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Answer { .. } | Self::Look { .. } => PIN,
            Self::Check => OPEN,
        }
    }
}
