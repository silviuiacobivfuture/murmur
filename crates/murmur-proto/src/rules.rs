//! Who may ask for what. The one table that the daemon's guard reads: every
//! request has a line, or this does not compile. `tests/rules.rs` holds a copy
//! in words, so nobody loosens a line without noticing.

mod agents;
mod machines;

use crate::{
    ArrangeAsk, ChangeAsk, ContextAsk, DefaultsAsk, DialogReply, PageAsk, Passage, PlaneAsk,
    Request, RoomAsk, RouteAsk, Sender, ShareAsk, SoundAsk, StartAsk, TaskAsk,
};

/// What a client has to show first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// Anybody may ask, agents and hooks too.
    Nothing,
    /// Its handler checks a password, a PIN or a code in it, or the connection.
    Proof,
    /// The Human is logged in where the client is, or it is the page. If the room has a
    /// PIN, that too.
    Login,
    /// The password of murmur each time. It takes something away for good.
    Password,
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
    /// a LOGIN, or is open on the machine that serves it.
    pub manages: bool,
}

pub(crate) const fn rule(needs: Needs) -> Rule {
    Rule {
        needs,
        passage: Passage::Passes,
        manages: false,
    }
}

const OPEN: Rule = rule(Needs::Nothing);
const LOGIN: Rule = rule(Needs::Login);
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
            | Self::Find(_)
            | Self::Handover { .. }
            | Self::OpenDialog { .. }
            | Self::DialogDone { .. }
            | Self::Inbox
            | Self::MarkRead { .. }
            | Self::Title(_)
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
            // Its handler wants the one of now.
            Self::ChangePassword { .. } => rule(Needs::Proof).manages(),
            Self::Leave => LOGIN.manages(),

            Self::Send {
                from: Sender::User, ..
            } => LOGIN.waits(),
            Self::Send { .. } => OPEN.waits(),
            // Saying no is always possible. A note is a message in the Human's
            // name, also when it goes with a no.
            // That note waits, and the no does not.
            Self::Decide { allow, note, .. } => match (allow, note.trim().is_empty()) {
                (true, _) => LOGIN.waits(),
                (false, false) => LOGIN,
                (false, true) => OPEN,
            },
            Self::AnswerDialog { reply, .. } => match reply {
                DialogReply::Allow(false) => OPEN,
                _ => LOGIN.waits(),
            },
            Self::AnswerRole { allow: false, .. } => OPEN,
            Self::AnswerRole { .. } | Self::AskRole { .. } | Self::RestartAgent { .. } => {
                LOGIN.refused()
            }
            // They can hold secrets, or say much about the Human.
            Self::Work(_) | Self::Block(_) | Self::Machine(_) => LOGIN.refused(),

            Self::DismissAgent { .. }
            | Self::Update { .. }
            | Self::RenameMachine { .. }
            | Self::SetLimits { .. }
            | Self::SetFileLimits { .. }
            | Self::SetPopups { .. }
            | Self::Invite { .. }
            | Self::CancelInvitation { .. }
            | Self::NameHuman { .. }
            | Self::SetWeb { .. }
            | Self::PairPhone
            | Self::RevokePhone { .. }
            | Self::CancelRole { .. }
            | Self::SetMainOrder { .. }
            | Self::WaitForLead
            | Self::AllowStart { .. } => LOGIN,

            Self::RemoveMachine { .. } | Self::RemoveHuman { .. } => rule(Needs::Password),
            Self::Log(ask) => ask.rule(),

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
            Self::Login(ask) => ask.rule(),
            Self::Sounds(ask) => ask.rule(),
            Self::Share(ask) => ask.rule(),
            Self::Drive(ask) => ask.rule(),
            Self::Page(ask) => ask.rule(),
        }
    }
}

impl RoomAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Change { .. }
            | Self::LeadNotes { .. }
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
            Self::Answer { allow: true, .. } => LOGIN,
        }
    }
}

impl TaskAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::List { .. }
            | Self::Show { .. }
            | Self::Refresh
            | Self::Flow { .. }
            // Its handler asks for the PIN if murmur would check less.
            | Self::Levels { .. }
            | Self::Pace { set: None, .. } => OPEN,
            Self::Pace { set: Some(_), .. } | Self::Gate { .. } => LOGIN,
            Self::Act {
                from: Sender::User, ..
            } => LOGIN.waits(),
            Self::Plan {
                from: Sender::User, ..
            } => LOGIN.waits(),
            // What an agent may do to a task is in `TaskAct::allowed`.
            Self::Act { .. } | Self::Plan { .. } => OPEN.waits(),
        }
    }
}

impl PlaneAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::Accounts => OPEN,
            Self::Check { .. }
            | Self::Connect { .. }
            | Self::Disconnect { .. }
            | Self::Projects { .. }
            | Self::Rename { .. }
            | Self::Use { .. } => LOGIN,
        }
    }
}

impl ArrangeAsk {
    fn rule(&self) -> Rule {
        match self {
            Self::RenameRoom { .. } => LOGIN.manages(),
            Self::RenameAgent { .. } => LOGIN.waits(),
            // It names Claudes that never had to do with murmur.
            Self::RemoveConversation { .. } | Self::FindClaudes | Self::MoveAgent { .. } => LOGIN,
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
            // Their handlers let only the router or the Human do it.
            Self::Chat { .. } | Self::Places { .. } | Self::HandOn { .. } => OPEN,
            Self::Set { .. } | Self::Tune { .. } | Self::Turn { .. } => LOGIN,
            // In the name of the Human, as `Request::Send`.
            Self::Say { .. } | Self::Elsewhere { .. } => LOGIN.waits(),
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
            | Self::Help(_) => LOGIN,
        }
    }
}

impl ShareAsk {
    fn rule(&self) -> Rule {
        match self {
            // Reading, as in `Request::History`: also what others share with this Human.
            Self::Show | Self::Done { .. } => OPEN,
            Self::Give { .. } => rule(Needs::Password),
            // Like a no, which is always possible.
            Self::End { .. } => OPEN,
            Self::Guest { .. } => LOGIN.refused(),
        }
    }
}

impl SoundAsk {
    fn rule(&self) -> Rule {
        match self {
            // The handler refuses an agent all but the first.
            Self::Show
            | Self::Desk
            | Self::Used { .. }
            | Self::Here { .. }
            | Self::Played { .. } => OPEN,
            Self::Set { .. } | Self::Volume { .. } | Self::Test { .. } => LOGIN,
        }
    }
}

impl PageAsk {
    fn rule(&self) -> Rule {
        match self {
            // Only the page may ask, and the password is in it.
            Self::SignIn { .. } => rule(Needs::Proof),
            Self::Move { .. } | Self::Never { .. } | Self::Known { .. } | Self::EndAll { .. } => {
                LOGIN
            }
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
            | Self::Answer { .. } => LOGIN.refused(),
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
