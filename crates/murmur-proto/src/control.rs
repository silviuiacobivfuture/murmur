//! What the Human sees and sets on any of their machines from each other one, and from
//! the page. There is one way for all of it: a request that this machine could carry out
//! itself, and the machine that is to do it. That one decides and checks the proof.

use murmur_core::{Label, Popups};
use serde::{Deserialize, Serialize};

use crate::{
    Area, ArrangeAsk, DefaultsAsk, DriveAsk, Failure, FirstPin, KeyAct, LocalAsk, LocalPlace,
    NetChange, Nets, Permits, Permitted, PlaneAsk, Pressed, Reply, Request, RouteAsk, Secret,
    SoundAsk, StartFolders, StartWindows, Storage, StreamOf, Tune, UpdateAsk, room::is_false,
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
    /// `ControlReply::Permits`: what each of the Human's machines is open for.
    Permits,
    /// One yes for several parts, or their end, which needs no PIN.
    /// `ControlReply::Permitted`.
    Permit {
        machine: Label,
        allowed: bool,
        /// Empty means all.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        parts: Vec<Area>,
        /// For new agents. `None` keeps those that there are.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folders: Option<StartFolders>,
        /// Of the room. For the first yes from another machine, and after the PIN changed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<Secret>,
    },
    /// The Human saw the offer for this machine, and wants to decide another time. It
    /// is not made again, see `Status::offers_permits`.
    NotNow,
    /// The machine can still be reached, so what it tries stays.
    Keep { machine: Label, id: String },
    /// `ControlReply::Waiting`.
    Waiting,
    /// Forgets one that waits.
    TakeBack { id: String },
    /// Presses a key of murmur on the machine that Moonlight shows here. Only for the key
    /// itself. `ControlReply::Pressed`.
    Press { act: KeyAct, of: StreamOf },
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
    /// This machine first.
    Permits {
        machines: Vec<Permits>,
    },
    Permitted {
        parts: Vec<Permitted>,
    },
    /// Whether that machine is the one in the stream.
    Streams {
        is_it: bool,
    },
    Pressed {
        machine: Label,
        done: Pressed,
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
    /// Whether new agents there get a window.
    #[serde(default, skip_serializing_if = "StartWindows::is_default")]
    pub start_windows: StartWindows,
    /// Whether the router asks before every message.
    pub always_ask: bool,
    /// The model and the effort of the router there. Empty is its own.
    #[serde(default, skip_serializing_if = "Tune::is_empty")]
    pub router: Tune,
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
            | Self::Sounds(SoundAsk::Show)
            // The handler wants a PIN in the room, as for what an agent did.
            | Self::Drive(DriveAsk::Look { .. })
            | Self::Local(LocalAsk::Look | LocalAsk::Check) => ControlKind::Reads,
            Self::SetLimits { .. }
            | Self::SetFileLimits { .. }
            | Self::SetPopups { .. }
            | Self::Defaults(DefaultsAsk::Windows { .. })
            | Self::Sounds(SoundAsk::Volume { .. })
            | Self::SetFastSending { .. }
            | Self::Updates(UpdateAsk::Look { .. })
            | Self::Route(RouteAsk::Set { .. } | RouteAsk::Tune { .. })
            | Self::Arrange(ArrangeAsk::MoveAgent { .. })
            | Self::Local(LocalAsk::Cursor { .. } | LocalAsk::Screen { .. }) => ControlKind::CanWait,
            Self::CreateRoom { .. }
            | Self::Defaults(DefaultsAsk::Password { .. } | DefaultsAsk::Pin { .. })
            | Self::Arrange(ArrangeAsk::RenameRoom { .. })
            // It names Claudes and folders, so it is more than a look.
            | Self::Arrange(ArrangeAsk::FindClaudes)
            | Self::EnableAgent { .. }
            | Self::Sounds(SoundAsk::Test { .. })
            // For a conversation as it is now, so it is never done later.
            | Self::Drive(DriveAsk::Set { .. } | DriveAsk::Run { .. } | DriveAsk::Fresh { .. })
            // They name programs, addresses and texts of the Human, so they are more than a look.
            | Self::Drive(
                DriveAsk::Parts { .. } | DriveAsk::Memory { .. } | DriveAsk::Change { .. },
            )
            | Self::AcceptInvitation { .. }
            // The key goes to that machine, and it asks Plane itself.
            | Self::Plane(PlaneAsk::Check { .. } | PlaneAsk::Connect { .. } | PlaneAsk::Projects { .. })
            // The windows of new agents run it.
            | Self::Local(
                LocalAsk::Terminal { .. }
                | LocalAsk::AtLogin { enabled: true }
                | LocalAsk::InstallKeys { .. }
                | LocalAsk::RemoveKeys
                | LocalAsk::TestKeys { .. }
                | LocalAsk::TryScreen,
            ) => ControlKind::Now,
            // It is one for all machines. From here it says first what ends.
            Self::SetWeb { enabled: true } => ControlKind::Now,
            Self::SetWeb { enabled: false } => ControlKind::Cuts,
            Self::Leave
            | Self::Local(
                LocalAsk::Restart
                | LocalAsk::Repair
                | LocalAsk::Rollback
                // The machine is away after its next start.
                | LocalAsk::AtLogin { enabled: false },
            ) => ControlKind::Cuts,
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
    /// What is allowed there. Any own machine may know, as it may ask for it.
    Permits,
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
    /// Whether this is the machine in the stream, and somebody sees it now.
    Streams(StreamOf),
    /// The same, and then what the key does.
    Press {
        act: KeyAct,
        of: StreamOf,
    },
}

/// A request without any secret of a room in it. A key of Plane and an invitation are
/// for the machine that gets them, and only the two machines can read what they say to
/// each other.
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
            // The proof stands in for it. A key of a server goes to the machine that gets it.
            Self::Drive(DriveAsk::Change { password, .. }) => {
                *password = None;
                (None, None)
            }
            Self::ChangeNets { password, .. } => {
                *password = Secret::default();
                (None, None)
            }
            _ => (None, None),
        }
    }
}
