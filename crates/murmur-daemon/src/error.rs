mod control;
mod defaults;
mod help;
mod machine;
mod role;
mod route;
mod start;
mod work;

use std::{fmt, path::PathBuf};

use murmur_client::ClientError;
use murmur_core::{Address, Diagnostic, Label};
use murmur_engine::{DialogError, EngineError};
use murmur_net::NetError;
use murmur_pair::PairError;
use murmur_plane::PlaneError;
use murmur_proto::{ProofProblem, Refused, SshProblem};
use murmur_store::StoreError;
use murmur_tailnet::TailnetError;
use murmur_web::WebError;

pub use self::{
    control::ControlError, defaults::DefaultsError, help::HelpError, machine::MachineError,
    role::RoleError, route::RouteError, start::StartError, work::WorkError,
};
use crate::{ClipboardError, InvitationError, plane::PlaneProblem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonError {
    NoRoom,
    AlreadyInRoom,
    Removed,
    Locked,
    PasswordNeeded,
    PasswordReplaced,
    NothingToProve,
    NotOffered,
    JoinIncomplete,
    FileUnavailable,
    /// The Human stopped a file on its way.
    Cancelled,
    /// It is not on its way any more, or nothing is left to fetch.
    TransferOver,
    NotAFile(PathBuf),
    PageOff,
    Io(String),
    Engine(EngineError),
    Store(StoreError),
    Net(NetError),
    Pair(PairError),
    Tailnet(TailnetError),
    Client(ClientError),
    Web(WebError),
    Clipboard(ClipboardError),
    Invitation(InvitationError),
    Role(RoleError),
    Defaults(DefaultsError),
    Control(ControlError),
    Route(RouteError),
    Help(HelpError),
    Start(StartError),
    Ssh(SshProblem),
    Proof(ProofProblem),
    Dialog(DialogError),
    Work(WorkError),
    Machine(MachineError),
    Refused(Refused),
    Plane(PlaneError),
    PlaneSetup(PlaneProblem),
    /// A problem with one machine, if its name is known.
    About(Option<Label>, Box<Self>),
    /// The clocks of this machine and another one are too far apart, or this
    /// one's seems wrong.
    Clock(Option<Label>),
    /// Too many local clients.
    Busy,
    UpdateStart(String),
    /// An update was started and never heard of again.
    UpdateSilent,
    NotRestartable(Address),
    /// This machine is on another net than the room.
    OtherNet {
        room: String,
        here: Option<String>,
    },
    /// This machine is not registered for a net.
    NotOnNet(Label),
    /// The client does not tell which network this is.
    NetUnidentified,
    /// This machine's client has no login for a net.
    NoLogin {
        net: Label,
        /// Unless it is Tailscale's own.
        server: Option<String>,
    },
    UnknownRoom(String),
    /// More than one room fits.
    AmbiguousRoom(String),
    /// The Claude instance takes part in this other room.
    AgentElsewhere(Label),
    /// The PIN of this other room protects the web page.
    PageElsewhere(Label),
}

macro_rules! wrap {
    ($($variant:ident($source:ty)),+) => {
        $(impl From<$source> for DaemonError {
            fn from(error: $source) -> Self {
                Self::$variant(error)
            }
        })+

        impl DaemonError {
            /// The library error this wraps, which explains itself.
            fn inner(&self) -> Option<&dyn Diagnostic> {
                match self {
                    $(Self::$variant(error) => Some(error),)+
                    Self::About(_, error) => Some(error.as_ref()),
                    _ => None,
                }
            }
        }
    };
}

wrap!(
    Control(ControlError),
    Help(HelpError),
    Engine(EngineError),
    Store(StoreError),
    Net(NetError),
    Pair(PairError),
    Tailnet(TailnetError),
    Client(ClientError),
    Web(WebError),
    Clipboard(ClipboardError),
    Invitation(InvitationError),
    Role(RoleError),
    Defaults(DefaultsError),
    Route(RouteError),
    Start(StartError),
    Ssh(SshProblem),
    Proof(ProofProblem),
    Dialog(DialogError),
    Work(WorkError),
    Machine(MachineError),
    Refused(Refused),
    Plane(PlaneError),
    PlaneSetup(PlaneProblem)
);

impl From<std::io::Error> for DaemonError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl DaemonError {
    /// Adds which machine it is about.
    pub(crate) fn about(self, machine: Option<Label>) -> Self {
        Self::About(machine, Box::new(self))
    }

    /// Code, message, reason and fix of this crate's own errors.
    fn parts(&self) -> (&'static str, String, String, &'static str) {
        let (code, message, why, fix) = match self {
            Self::NoRoom => (
                "room.none",
                "this machine is not in a room",
                "nothing can be sent or received until it is",
                "run `murmur setup`",
            ),
            Self::AlreadyInRoom => (
                "room.already_joined",
                "this machine is already in that room, or in another one",
                "being in several at once has to be asked for",
                "run `murmur status` to see its rooms, or `murmur room new` for another one",
            ),
            Self::Removed => (
                "room.removed",
                "this machine was removed from the room",
                "another machine in the room removed it",
                "run `murmur leave`, then `murmur join` to come back",
            ),
            Self::Locked => (
                "control.locked",
                "this action needs your PIN",
                "a PIN protects actions that only the Human may take",
                "run the command in a terminal, or use the window or your phone",
            ),
            Self::PasswordNeeded => (
                "pin.password_needed",
                "the first PIN needs the room password",
                "it shows that you set the PIN, and not a program",
                "enter the room password as well",
            ),
            Self::PasswordReplaced => (
                "pin.password_replaced",
                "the PIN cannot be set or reset here",
                "the room password was changed on this machine without the old one",
                "set the PIN on another machine of this room",
            ),
            Self::NothingToProve => (
                "pin.several_machines",
                "the first PIN cannot be set while you have several machines in this room",
                "you were invited, so no password shows that it is you and not a program",
                "remove your other machines from the room, set the PIN and invite them again",
            ),
            Self::NotOffered => (
                "room.not_offered",
                "that machine has no room to join",
                "it has not created or joined one yet",
                "run `murmur status` on that machine",
            ),
            Self::JoinIncomplete => (
                "room.join_incomplete",
                "the password was accepted, but the room did not arrive",
                "the connection to the other machine was interrupted",
                "keep both machines online; it continues by itself",
            ),
            Self::Clock(machine) => {
                let message = match machine {
                    Some(name) => format!("the clocks here and on {name} are over a day apart"),
                    None => "this machine's clock seems to be wrong".into(),
                };
                return (
                    "room.clock",
                    message,
                    "the newest password and PIN win, and a wrong clock makes that unclear".into(),
                    "set the time automatically on both machines, then try again",
                );
            }
            Self::FileUnavailable => (
                "file.unavailable",
                "the file is not here yet",
                "no machine that has it is online",
                "switch on the machine that sent it, then try again",
            ),
            Self::Cancelled => (
                "file.cancelled",
                "the file did not arrive, because you stopped it",
                "murmur does not fetch a file that you stopped",
                "fetch the rest in Transfers, or save the file",
            ),
            Self::TransferOver => (
                "file.transfer_over",
                "this file is not on its way any more",
                "it arrived, or it ended before murmur started again",
                "to get the file, save it from the message or the clipboard",
            ),
            Self::NotAFile(path) => {
                let message = format!("{} cannot be sent", path.display());
                let why = "it is no file or folder, or its path is not absolute";
                return ("file.not_a_file", message, why.into(), "check the path");
            }
            Self::UnknownRoom(typed) => {
                let message = format!("this machine is in no room called {typed}");
                let why = "it is the name of a room, or the beginning of its ID";
                let fix = "run `murmur room list` to see them";
                return ("room.unknown", message, why.into(), fix);
            }
            Self::AmbiguousRoom(typed) => {
                return (
                    "room.ambiguous",
                    format!("this machine is in several rooms called {typed}"),
                    "different Humans can give their rooms the same name".into(),
                    "use the beginning of the ID, as shown by `murmur room list`",
                );
            }
            Self::AgentElsewhere(name) => {
                return (
                    "agent.elsewhere",
                    format!("this agent is in the room {name}"),
                    "an agent can be in only one room at a time".into(),
                    "run `/murmur move <room>` to move it",
                );
            }
            Self::PageElsewhere(name) => {
                return (
                    "web.elsewhere",
                    format!("the PIN of the room {name} protects the web page"),
                    "all rooms of a machine share one page".into(),
                    "do this in that room",
                );
            }
            Self::Busy => (
                "daemon.busy",
                "too many programs use murmur at once",
                "each open window, phone and waiting agent counts as one",
                "close some, then try again",
            ),
            Self::UpdateStart(detail) => {
                return (
                    "update.start",
                    "the update could not be started".into(),
                    detail.clone(),
                    "run `murmur update` in a terminal on that machine",
                );
            }
            Self::UpdateSilent => (
                "update.silent",
                "the update did not finish",
                "it was started, but said nothing for 15 minutes",
                "run `murmur update` in a terminal on that machine",
            ),
            Self::NotRestartable(agent) => {
                return (
                    "agent.not_restartable",
                    format!("{agent} cannot be restarted from here"),
                    "only a Claude that was started with `murmur claude` can be started again"
                        .into(),
                    "end it, and continue it in its terminal with `murmur claude --continue`",
                );
            }
            Self::OtherNet { room, here } => {
                let here = here.as_ref();
                return (
                    "net.other",
                    format!("this room is on the net {room}, and this machine is not"),
                    here.map_or("it is on no network murmur knows".into(), |here| {
                        format!("it is on {here} now")
                    }),
                    "run `murmur net` to see the nets, and `murmur net use <name>` to switch",
                );
            }
            Self::NotOnNet(net) => {
                return (
                    "net.not_registered",
                    format!("this machine may not work on the net {net}"),
                    "the Human has not registered it for that net, or took it off".into(),
                    "run `murmur net allow <net> <machine>` on another machine, or `murmur net move <net>` \
                     here if the room is there now",
                );
            }
            Self::NetUnidentified => (
                "net.unidentified",
                "murmur cannot tell which network this machine is on",
                "Tailscale is not connected, or too old to say",
                "run `murmur doctor`",
            ),
            Self::NoLogin { net, server } => {
                let why = match server {
                    Some(server) => format!("its server is {server}"),
                    None => "it is a network of Tailscale itself".into(),
                };
                return (
                    "net.no_login",
                    format!("this machine is not logged in to the net {net}"),
                    why,
                    "log in to it with `tailscale login`, then try again",
                );
            }
            Self::PageOff => (
                "web.off",
                "the web page is off",
                "a phone can only be paired while the page is on",
                "run `murmur web enable`",
            ),
            Self::Io(detail) => {
                return (
                    "daemon.storage",
                    "murmur could not use its data folder".into(),
                    detail.clone(),
                    "check the folder's permissions and free space",
                );
            }
            _ => (
                "daemon.internal",
                "murmur failed",
                "",
                "run `murmur doctor`",
            ),
        };
        (code, message.into(), why.into(), fix)
    }
}

impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Self::About(machine, error) = self {
            let name = machine.as_ref().map_or("the other machine", Label::as_str);
            return match error.as_ref() {
                Self::Net(NetError::NotMember) => write!(f, "{name} refused this machine"),
                Self::Net(NetError::Outdated { here: true }) => {
                    write!(f, "murmur here is too old to talk to {name}")
                }
                Self::Net(NetError::Outdated { here: false }) => {
                    write!(f, "murmur on {name} is too old to talk to this machine")
                }
                other => write!(f, "{name}: {other}"),
            };
        }
        match self.inner() {
            Some(error) => fmt::Display::fmt(error, f),
            None => f.write_str(&self.parts().1),
        }
    }
}

impl std::error::Error for DaemonError {}

impl Diagnostic for DaemonError {
    fn code(&self) -> &'static str {
        self.inner().map_or_else(|| self.parts().0, |e| e.code())
    }

    fn why(&self) -> String {
        self.inner().map_or_else(|| self.parts().2, |e| e.why())
    }

    fn fix(&self) -> String {
        let inner = self.inner();
        inner.map_or_else(|| self.parts().3.into(), |e| e.fix())
    }
}
