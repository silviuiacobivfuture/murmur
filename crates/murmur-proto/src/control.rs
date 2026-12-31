//! What the Human sees and sets on any of their machines from each other one, and from
//! the page. There is one way for all of it: a request that this machine could carry out
//! itself, and the machine that is to do it. That one decides and checks the proof.

use murmur_core::{Label, Popups};
use serde::{Deserialize, Serialize};

use crate::{
    ArrangeAsk, DefaultsAsk, Failure, FirstPin, LocalAsk, LocalPlace, NetChange, Nets, Reply,
    Request, RouteAsk, Secret, Storage, UpdateAsk, room::is_false,
};

/// How long another network is tried before the machine goes back by itself.
pub const TRY_SECONDS: u64 = 120;
/// How long a change waits for a machine that is away.
pub const WAITS_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Changes that may wait at once.
pub const MAX_WAITING: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum ControlAsk {
    /// All that can be set on a machine, as it is now. `ControlReply::Settings`.
    Look {
        machine: Label,
        /// Another room of that machine, by name or beginning of ID.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        room: Option<String>,
    },
    /// Has a machine carry out a request, see `Request::control`.
    Do {
        machine: Label,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        room: Option<String>,
        change: Box<Request>,
        /// The Human knows what happens, see `ControlReply::Warns`.
        #[serde(default, skip_serializing_if = "is_false")]
        sure: bool,
        /// Of the shared room. Only to replace a default password or PIN there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<Secret>,
    },
    /// Brings another machine into a room that this one is in.
    Bring {
        machine: Label,
        /// By name or beginning of ID.
        into: String,
        /// What the machine is called there. `None`: as here.
        name: Option<Label>,
        /// Of that room.
        password: Secret,
    },
    /// The yes for a machine to be set from the others, or its end, which needs no PIN.
    Allow {
        machine: Label,
        allowed: bool,
        /// As in `SshAsk::Allow`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Secret>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<Secret>,
    },
    /// The machine can still be reached, so what it tries stays.
    Keep { machine: Label, id: String },
    /// `ControlReply::Waiting`.
    Waiting,
    /// Forgets one that waits.
    TakeBack { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum ControlReply {
    Settings(Box<MachineSettings>),
    /// What the request itself is answered with.
    Done {
        answer: Box<Reply>,
    },
    /// Nothing happened yet. The same request with `sure` does it.
    Warns {
        lines: Vec<String>,
    },
    /// It happens now, and ends by itself unless `ControlAsk::Keep` comes in time.
    Trying {
        id: String,
        seconds: u64,
        text: String,
    },
    /// The machine is away, and gets it when it is back.
    Waits {
        id: String,
    },
    Waiting {
        changes: Vec<WaitingChange>,
    },
}

/// A change for a machine that is away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingChange {
    pub id: String,
    pub machine: Label,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    pub change: Request,
    /// In Unix milliseconds.
    pub since: u64,
    /// The PIN is never stored, so after a restart it has to be asked for again.
    pub needs_pin: bool,
    /// Why the machine did not do it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Failure>,
}

/// What the Human allowed on a machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Allowed {
    #[default]
    No,
    Yes,
    /// The PIN changed since.
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineSettings {
    /// These settings, from other machines.
    pub control: Allowed,
    pub starts: Allowed,
    pub ssh: Allowed,
    pub popups: Popups,
    pub fast_sending: bool,
    /// Whether it looks for new versions.
    pub update_check: bool,
    /// Whether the router asks before every message.
    pub always_ask: bool,
    pub storage: Storage,
    pub default_password: bool,
    pub default_pin: bool,
    /// The address of the page, if this machine serves it.
    pub page: Option<String>,
    pub phones: Vec<Label>,
    pub rooms: Vec<ControlRoom>,
    pub nets: Option<Nets>,
    /// What the program keeps, or why it does not say.
    pub local: Option<LocalPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_problem: Option<Failure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlRoom {
    pub id: String,
    pub name: Label,
    pub machines: usize,
    /// The one that both machines are in.
    pub is_shared: bool,
}

/// How a machine treats a request that comes from another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    /// It changes nothing, so it needs no more than what machines tell anyway.
    Reads,
    /// It can also be done later, if the machine is away.
    CanWait,
    Now,
    /// It ends something, or the way to the machine. The Human hears so first.
    Cuts,
    /// It can end the way to the machine for good, so it is only tried at first.
    Tries,
}

impl Request {
    /// Whether another machine of the Human may ask for this. All else is refused.
    pub fn control(&self) -> Option<ControlKind> {
        Some(match self {
            Self::Storage
            | Self::Nets
            | Self::Defaults(DefaultsAsk::Show)
            | Self::Route(RouteAsk::Show)
            | Self::Local(LocalAsk::Look | LocalAsk::Check) => ControlKind::Reads,
            Self::SetLimits { .. }
            | Self::SetFileLimits { .. }
            | Self::SetPopups { .. }
            | Self::SetFastSending { .. }
            | Self::Updates(UpdateAsk::Look { .. })
            | Self::Route(RouteAsk::Set { .. })
            | Self::Local(LocalAsk::Cursor { .. }) => ControlKind::CanWait,
            Self::CreateRoom { .. }
            | Self::Defaults(DefaultsAsk::Password { .. } | DefaultsAsk::Pin { .. })
            | Self::Arrange(ArrangeAsk::RenameRoom { .. })
            // The windows of new agents run it.
            | Self::Local(
                LocalAsk::Terminal { .. }
                | LocalAsk::InstallKeys { .. }
                | LocalAsk::RemoveKeys
                | LocalAsk::TestKeys { .. },
            ) => ControlKind::Now,
            // It is one for all machines. From here it says first what ends.
            Self::SetWeb { enabled: true } => ControlKind::Now,
            Self::SetWeb { enabled: false } => ControlKind::Cuts,
            Self::Leave | Self::Local(LocalAsk::Restart | LocalAsk::Repair) => ControlKind::Cuts,
            Self::ChangeNets {
                change: NetChange::Use { .. },
                ..
            } => ControlKind::Tries,
            _ => return None,
        })
    }
}

/// From machine to machine, in `PeerAsked`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerControl {
    Look {
        room: Option<String>,
    },
    Do(Box<Errand>),
    /// See `ControlAsk::Bring`.
    Bring {
        invitation: Secret,
        name: Label,
        /// The password of that room was shown where the Human is.
        verifier: Vec<u8>,
    },
    Keep {
        id: String,
    },
}

/// A request without any secret in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Errand {
    pub change: Request,
    #[serde(default)]
    pub room: Option<String>,
    #[serde(default)]
    pub sure: bool,
    #[serde(default)]
    pub sealed: Sealed,
}

/// Secrets in the form in which a machine keeps them, which can only check them.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sealed {
    pub password: Option<Vec<u8>>,
    pub pin: Option<Vec<u8>>,
}

impl std::fmt::Debug for Sealed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (password, pin) = (self.password.is_some(), self.pin.is_some());
        write!(f, "Sealed(password: {password}, pin: {pin})")
    }
}

impl Request {
    /// Takes the secrets out, for another machine. They come back as typed: the
    /// password first, then the PIN. The proof stands in for those that only show who
    /// asks.
    pub fn take_secrets(&mut self) -> (Option<Secret>, Option<Secret>) {
        match self {
            Self::CreateRoom { password, pin, .. } => {
                let pin = match std::mem::take(pin) {
                    FirstPin::New(new) => Some(new),
                    kept => {
                        *pin = kept;
                        None
                    }
                };
                (password.take(), pin)
            }
            Self::Defaults(DefaultsAsk::Password { new, current }) => {
                *current = None;
                (new.take(), None)
            }
            Self::Defaults(DefaultsAsk::Pin { new, current }) => {
                *current = None;
                (None, new.take())
            }
            Self::ChangeNets { password, .. } => {
                *password = Secret::default();
                (None, None)
            }
            _ => (None, None),
        }
    }
}
