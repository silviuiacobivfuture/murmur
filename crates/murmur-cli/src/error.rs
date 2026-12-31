use std::{fmt, path::PathBuf};

use murmur_client::ClientError;
use murmur_core::{CoreError, Diagnostic};
use murmur_proto::Failure;
use murmur_tailnet::TailnetError;

use crate::refused::Refused;

/// Exit codes, as documented in `murmur --help`.
pub mod exit {
    pub const OK: u8 = 0;
    pub const FAILED: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const NO_DAEMON: u8 = 3;
    pub const DECLINED: u8 = 4;
    pub const INTERRUPTED: u8 = 130;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    Client(ClientError),
    Core(CoreError),
    Tailnet(TailnetError),
    /// The command line could not be understood.
    Usage {
        message: String,
        fix: String,
    },
    /// A value is missing and there is no terminal to ask for it.
    NeedsInput {
        what: &'static str,
        flag: &'static str,
    },
    Declined,
    Interrupted,
    PasswordMismatch,
    PasswordMissing,
    PinMismatch,
    PinAlreadySet,
    PinNotSet,
    PinNeedsTerminal,
    PasswordNeedsTerminal,
    NothingToSend,
    /// Inside Claude Code, where the Human is not the one typing.
    UnnamedAgent,
    /// Only the Human may do this, and not here.
    Refused(Refused),
    File {
        path: PathBuf,
        detail: String,
    },
    Input(String),
    /// The terminal cannot be used to ask.
    Terminal(String),
    UnknownItem {
        id: String,
        list: &'static str,
    },
    AmbiguousItem(String),
    NoFiles(String),
    UnknownCode(String),
    UnknownTopic(String),
    AlreadyJoined(String),
    /// What was typed is not an invitation.
    Invitation,
    UnknownRoom {
        name: String,
        why: String,
    },
    AmbiguousRoom(String),
    /// With what was seen instead.
    NoRooms(String),
    DaemonTimeout,
    UnexpectedReply,
    /// A required item is missing.
    Requirements,
    ServiceUnsupported(String),
    ServiceFailed(String),
    /// A Tailscale setting could not be changed.
    SettingFailed(String),
    /// The firewall of macOS did not take murmur onto its list.
    FirewallFailed,
    /// Why murmur could not be added to Claude Code.
    PluginFailed(String),
    /// Why Tailscale could not be installed.
    InstallFailed(String),
    /// Why the address of a private network cannot be used. Never repeats it,
    /// since it may hold a password.
    ServerAddress(&'static str),
    ServerUnreachable {
        server: String,
        detail: String,
    },
    Output(String),
    /// The same error, with a better guess at what to do.
    Meant {
        error: Box<Self>,
        fix: String,
    },
    /// An error that was already shown.
    Reported(Box<Self>),
    /// The reader of our output stopped reading, as `head` does.
    OutputClosed,
}

impl From<ClientError> for CliError {
    fn from(error: ClientError) -> Self {
        Self::Client(error)
    }
}

impl From<TailnetError> for CliError {
    fn from(error: TailnetError) -> Self {
        match error {
            TailnetError::LoginCancelled => Self::Interrupted,
            error => Self::Tailnet(error),
        }
    }
}

impl From<CoreError> for CliError {
    fn from(error: CoreError) -> Self {
        Self::Core(error)
    }
}

impl CliError {
    /// The error in the form all interfaces show.
    pub fn failure(&self) -> Failure {
        match self {
            Self::Client(error) => error.failure(),
            Self::Meant { error, fix } => Failure {
                fix: fix.clone(),
                ..error.failure()
            },
            other => Failure::from(other),
        }
    }

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Client(ClientError::Refused(_)) => exit::FAILED,
            Self::Client(_) | Self::DaemonTimeout => exit::NO_DAEMON,
            Self::Core(_)
            | Self::Usage { .. }
            | Self::NeedsInput { .. }
            | Self::ServerAddress(_)
            | Self::PinNeedsTerminal
            | Self::PasswordNeedsTerminal
            | Self::NothingToSend
            | Self::UnnamedAgent
            | Self::Refused(_) => exit::USAGE,
            Self::Declined => exit::DECLINED,
            Self::Interrupted => exit::INTERRUPTED,
            Self::Reported(error) | Self::Meant { error, .. } => error.exit_code(),
            Self::OutputClosed => exit::OK,
            _ => exit::FAILED,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Client(error) => error.fmt(f),
            Self::Core(error) => error.fmt(f),
            Self::Tailnet(error) => error.fmt(f),
            Self::Refused(error) => error.fmt(f),
            Self::Reported(error) | Self::Meant { error, .. } => error.fmt(f),
            Self::Usage { message, .. } => f.write_str(message),
            Self::NeedsInput { what, .. } => write!(f, "{what} is needed"),
            Self::Declined => f.write_str("nothing was changed"),
            Self::Interrupted => f.write_str("interrupted"),
            Self::PasswordMismatch => f.write_str("the two passwords are different"),
            Self::PasswordMissing => f.write_str("no password was entered"),
            Self::PinMismatch => f.write_str("the two PINs are different"),
            Self::PinAlreadySet => f.write_str("this room already has a PIN"),
            Self::PinNotSet => f.write_str("this room has no PIN"),
            Self::PinNeedsTerminal => f.write_str("the PIN can only be typed on a terminal"),
            Self::PasswordNeedsTerminal => {
                f.write_str("the murmur password can only be typed on a terminal here")
            }
            Self::NothingToSend => f.write_str("there is nothing to send"),
            Self::UnnamedAgent => f.write_str("the sending agent is not named"),
            Self::File { path, .. } => write!(f, "{} cannot be used", path.display()),
            Self::Input(_) => f.write_str("the input could not be read"),
            Self::Terminal(_) => f.write_str("murmur cannot read what you type here"),
            Self::UnknownItem { id, .. } => write!(f, "there is no item {id:?}"),
            Self::AmbiguousItem(id) => write!(f, "{id:?} matches more than one item"),
            Self::NoFiles(id) => write!(f, "{id} has no files to save"),
            Self::UnknownCode(code) => write!(f, "there is no error code {code:?}"),
            Self::UnknownTopic(topic) => write!(f, "the guide has nothing about {topic:?}"),
            Self::Invitation => f.write_str("this is not a complete invitation"),
            Self::AlreadyJoined(name) => write!(f, "this machine is already in room {name}"),
            Self::UnknownRoom { name, .. } => write!(f, "no room {name:?} was found"),
            Self::AmbiguousRoom(name) => {
                write!(f, "there is more than one room to choose from: {name}")
            }
            Self::NoRooms(_) => f.write_str("no room was found"),
            Self::DaemonTimeout => f.write_str("the murmur daemon took too long to answer"),
            Self::UnexpectedReply => f.write_str("the murmur daemon gave an unexpected answer"),
            Self::Requirements => f.write_str("this machine is not ready for murmur"),
            Self::ServiceUnsupported(_) => f.write_str("murmur cannot run as a service here"),
            Self::ServiceFailed(_) => f.write_str("the murmur service could not be changed"),
            Self::SettingFailed(_) => f.write_str("the Tailscale setting was not changed"),
            Self::FirewallFailed => f.write_str("the firewall was not changed"),
            Self::PluginFailed(_) => f.write_str("murmur was not added to Claude Code"),
            Self::InstallFailed(_) => f.write_str("Tailscale could not be installed"),
            Self::ServerAddress(_) => {
                f.write_str("the address of the network's server cannot be used")
            }
            Self::ServerUnreachable { server, .. } => {
                write!(
                    f,
                    "{server} does not answer as a Tailscale or Headscale server"
                )
            }
            Self::Output(_) | Self::OutputClosed => f.write_str("the result could not be written"),
        }
    }
}

impl std::error::Error for CliError {}

impl Diagnostic for CliError {
    fn code(&self) -> &'static str {
        match self {
            Self::Client(error) => error.code(),
            Self::Core(error) => error.code(),
            Self::Tailnet(error) => error.code(),
            Self::Refused(error) => error.code(),
            Self::Reported(error) | Self::Meant { error, .. } => error.code(),
            Self::Usage { .. } => "cli.usage",
            Self::NeedsInput { .. } => "cli.needs_input",
            Self::Declined => "cli.declined",
            Self::Interrupted => "cli.interrupted",
            Self::PasswordMismatch => "password.mismatch",
            Self::PasswordMissing => "password.missing",
            Self::PinMismatch => "pin.mismatch",
            Self::PinAlreadySet => "pin.already_set",
            Self::PinNotSet => "pin.not_set",
            Self::PinNeedsTerminal => "pin.needs_terminal",
            Self::PasswordNeedsTerminal => "room.password_needs_terminal",
            Self::NothingToSend => "message.empty",
            Self::UnnamedAgent => "agent.unnamed",
            Self::File { .. } => "file.unusable",
            Self::Input(_) => "cli.input",
            Self::Terminal(_) => "cli.terminal",
            Self::UnknownItem { .. } => "item.unknown",
            Self::AmbiguousItem(_) => "item.ambiguous",
            Self::NoFiles(_) => "item.no_files",
            Self::UnknownCode(_) => "explain.unknown",
            Self::UnknownTopic(_) => "docs.unknown",
            Self::Invitation => "invite.invalid",
            Self::AlreadyJoined(_) => "room.already_joined",
            Self::UnknownRoom { .. } => "room.not_found",
            Self::AmbiguousRoom(_) => "room.ambiguous",
            Self::NoRooms(_) => "room.none_found",
            Self::DaemonTimeout => "daemon.timeout",
            Self::UnexpectedReply => "daemon.unexpected_reply",
            Self::Requirements => "setup.requirements",
            Self::ServiceUnsupported(_) => "service.unsupported",
            Self::ServiceFailed(_) => "service.failed",
            Self::SettingFailed(_) => "tailnet.setting_failed",
            Self::FirewallFailed => "system.firewall_failed",
            Self::PluginFailed(_) => "claude.plugin_failed",
            Self::InstallFailed(_) => "setup.install_failed",
            Self::ServerAddress(_) => "setup.server_address",
            Self::ServerUnreachable { .. } => "setup.server_unreachable",
            Self::Output(_) | Self::OutputClosed => "cli.output",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Client(error) => return error.why(),
            Self::Core(error) => return error.why(),
            Self::Tailnet(error) => return error.why(),
            Self::Refused(error) => return error.why(),
            Self::ServerAddress(why) => return (*why).into(),
            Self::Reported(error) | Self::Meant { error, .. } => return error.why(),
            Self::File { detail, .. }
            | Self::Input(detail)
            | Self::Terminal(detail)
            | Self::ServiceUnsupported(detail)
            | Self::ServiceFailed(detail)
            | Self::SettingFailed(detail)
            | Self::PluginFailed(detail)
            | Self::InstallFailed(detail)
            | Self::ServerUnreachable { detail, .. }
            | Self::Output(detail) => return detail.clone(),
            Self::UnknownRoom { why, .. } | Self::NoRooms(why) => return why.clone(),
            Self::FirewallFailed => "macOS did not accept it, or the password was not given",
            Self::Usage { .. } => "the command line was not understood",
            Self::NeedsInput { .. } => {
                "murmur asks questions only on a terminal, and never with --json"
            }
            Self::Declined => "you answered no",
            Self::Interrupted => "you stopped the command before it finished",
            Self::PasswordMismatch => "the second entry did not repeat the first",
            Self::PasswordMissing => "the entry was empty",
            Self::PinMismatch => "the second entry did not repeat the first",
            Self::PinAlreadySet => "one PIN protects all machines in the room",
            Self::PinNotSet => "nobody has set one, so your actions are not protected by it",
            Self::PinNeedsTerminal => {
                "a PIN given by a script, by an agent or in a file would protect nothing"
            }
            Self::PasswordNeedsTerminal => {
                "this is only for the Human, and an agent runs commands too"
            }
            Self::NothingToSend => "there is no text and no file",
            Self::UnnamedAgent => {
                "this runs inside Claude Code, and a message without a named agent \
                 would count as written by the Human"
            }
            Self::UnknownItem { .. } => "it does not exist, or it is no longer listed",
            Self::AmbiguousItem(_) => "short IDs show only the first characters",
            Self::NoFiles(_) => "it contains only text",
            Self::UnknownCode(_) => "codes look like tailnet.shields_up",
            Self::UnknownTopic(_) => "no page has that name or mentions that word",
            Self::Invitation => "it begins with murmur- and is easily cut off or mistyped",
            Self::AlreadyJoined(_) => "setup prepares a machine for its first room only",
            Self::AmbiguousRoom(_) => "the choice must be clear before a password is sent",
            Self::Requirements => "something it cannot work without is missing",
            Self::DaemonTimeout => "it is busy or stuck",
            Self::UnexpectedReply => "the daemon may be an older or newer version",
            Self::OutputClosed => "the program reading it has stopped",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Client(error) => return error.fix(),
            Self::Core(error) => return error.fix(),
            Self::Tailnet(error) => return error.fix(),
            Self::Refused(error) => return error.fix(),
            Self::Reported(error) => return error.fix(),
            Self::Usage { fix, .. } | Self::Meant { fix, .. } => return fix.clone(),
            Self::NeedsInput { flag, .. } => return format!("use {flag}"),
            Self::UnknownItem { list, .. } => return format!("run `{list}` to see the IDs"),
            Self::NoFiles(id) => {
                return format!("run `murmur clip show {id}` to print a text clip");
            }
            Self::Declined => "run it again and answer yes, or add --yes",
            Self::Interrupted => "run the command again; it is safe to repeat",
            Self::PasswordMismatch => "run the command again and type the same password twice",
            Self::PasswordMissing => "enter your murmur password, or pipe it to --password-stdin",
            Self::PinMismatch => "run the command again and type the same PIN twice",
            Self::PinAlreadySet => "run `murmur pin change`",
            Self::PinNotSet => "run `murmur pin set`",
            Self::PinNeedsTerminal => {
                "run the command yourself in a terminal, outside Claude Code and without --json"
            }
            Self::PasswordNeedsTerminal => {
                "run it yourself in a terminal; a script adds --password-stdin and pipes it in"
            }
            Self::NothingToSend => "add a text, pipe one in, or add --file <path>",
            Self::UnnamedAgent => "add --as <name> with this agent's murmur name",
            Self::File { .. } => "check the path and its permissions",
            Self::Input(_) => "send data that is not plain text with --file",
            Self::Terminal(_) => {
                "open a new terminal window and type the command there; for setup: murmur setup"
            }
            Self::AmbiguousItem(_) => "use the full ID, which --json prints",
            Self::UnknownCode(_) => "run `murmur explain` to list all codes",
            Self::UnknownTopic(_) => "run `murmur docs` to list the pages",
            Self::Invitation => "copy all of it again, from `murmur-` to its end",
            Self::AlreadyJoined(_) => {
                "run `murmur room new <name>` or `murmur join <name>` to be in both"
            }
            Self::UnknownRoom { .. } | Self::NoRooms(_) => {
                "run `murmur doctor` on both machines, or name one with \
                 --through <address>"
            }
            Self::AmbiguousRoom(_) => "name one, or add --through <machine>",
            Self::Requirements => "follow the instructions above, then run `murmur setup` again",
            Self::DaemonTimeout => "try again, then run `murmur service restart`",
            Self::UnexpectedReply => "run `murmur service restart`",
            Self::ServiceUnsupported(_) => "start `murmur daemon` from your own startup script",
            Self::SettingFailed(_) => "run `sudo tailscale set --shields-up=false`",
            Self::FirewallFailed => "allow murmur in System Settings, Network, Firewall, Options",
            Self::PluginFailed(_) => "run `murmur plugin install`, which says more",
            Self::InstallFailed(_) => {
                "install it from https://tailscale.com/download, then run `murmur setup` again"
            }
            Self::ServerAddress(_) => "enter an address such as https://headscale.example.com",
            Self::ServerUnreachable { .. } => {
                "check the address with the person who runs the server, and this machine's \
                 internet connection"
            }
            Self::ServiceFailed(_) => "run `murmur doctor`",
            Self::Output(_) | Self::OutputClosed => {
                "check that the disk is not full and the terminal is open"
            }
        }
        .into()
    }
}
