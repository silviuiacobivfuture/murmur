//! What can go wrong on the way into another machine. One list for the daemon of
//! either side and for the command line.

use std::fmt;

use murmur_core::Diagnostic;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SshProblem {
    Away(String),
    /// The machine itself was asked for.
    Here,
    NoServer {
        system: String,
        port: u16,
    },
    NotAllowed(String),
    Paused(String),
    NoPin,
    WrongPin,
    /// Too many wrong ones.
    PinWait(String),
    /// Somebody else looks after the file with the keys.
    Managed(String),
    /// The server reads the keys from another place.
    KeysElsewhere(String),
    KeysOff,
    Administrator,
    NotInGroup(String),
    NoHostKey,
    BadKey,
    Busy,
    /// Why a command cannot be asked for.
    Command(String),
    /// The Human saw another user name.
    OtherUser,
    /// The result is not kept any more, or the yes did not arrive.
    Gone,
    NoClient,
    /// The server is there, and did not take the key.
    Refused(String),
    /// The server runs there, and nothing arrives.
    Closed {
        address: String,
        port: u16,
    },
    Failed(String),
}

/// How the Human turns the SSH server on. murmur never does.
pub fn server_steps(system: &str) -> &'static str {
    match system {
        "macos" => "on that Mac, open System Settings > General > Sharing and turn on Remote Login",
        "windows" => {
            "on that machine, open PowerShell as administrator; run \
             `Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0`, then \
             `Start-Service sshd`, then `Set-Service sshd -StartupType Automatic`"
        }
        _ => {
            "on that machine, install the package openssh-server (Arch: openssh); then run \
             `sudo systemctl enable --now sshd` (Debian and Ubuntu: `ssh` instead of `sshd`)"
        }
    }
}

impl fmt::Display for SshProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Away(machine) => write!(f, "{machine} is not connected now"),
            Self::Here => f.write_str("you are on this machine already"),
            Self::NoServer { port, .. } => {
                write!(f, "no SSH server answers on that machine at port {port}")
            }
            Self::NotAllowed(machine) => {
                write!(f, "{machine} does not let murmur open connections yet")
            }
            Self::Paused(machine) => {
                write!(f, "the PIN changed since you allowed SSH on {machine}")
            }
            Self::NoPin => f.write_str("SSH through murmur needs a PIN in this room"),
            Self::WrongPin => f.write_str("that machine did not accept the PIN"),
            Self::PinWait(why) => write!(f, "that machine takes no PIN now: {why}"),
            Self::Managed(path) => write!(f, "murmur cannot change {path} there"),
            Self::KeysElsewhere(place) => {
                write!(f, "the SSH server there reads keys from {place}")
            }
            Self::KeysOff => f.write_str("the SSH server there accepts no keys"),
            Self::Administrator => f.write_str("the user there is a Windows administrator"),
            Self::NotInGroup(user) => write!(f, "Remote Login there does not let {user} in"),
            Self::NoHostKey => f.write_str("that machine did not say how to recognise it"),
            Self::BadKey => f.write_str("this is not a key for one connection"),
            Self::Busy => f.write_str("that machine has too much to do for murmur now"),
            Self::Command(why) => write!(f, "murmur cannot ask for this command: {why}"),
            Self::OtherUser => f.write_str("another user runs murmur there now"),
            Self::Gone => f.write_str("there is no result of this command"),
            Self::NoClient => f.write_str("this machine has no SSH client"),
            Self::Refused(machine) => write!(f, "the SSH server of {machine} refused the login"),
            Self::Closed { address, port } => {
                write!(f, "port {port} of {address} cannot be reached from here")
            }
            Self::Failed(why) => write!(f, "that did not work: {why}"),
        }
    }
}

impl std::error::Error for SshProblem {}

impl Diagnostic for SshProblem {
    fn code(&self) -> &'static str {
        match self {
            Self::Away(_) => "ssh.away",
            Self::Here => "ssh.here",
            Self::NoServer { .. } => "ssh.no_server",
            Self::NotAllowed(_) => "ssh.not_allowed",
            Self::Paused(_) => "ssh.paused",
            Self::NoPin => "ssh.no_pin",
            Self::WrongPin => "ssh.wrong_pin",
            Self::PinWait(_) => "ssh.pin_wait",
            Self::Managed(_) => "ssh.managed",
            Self::KeysElsewhere(_) => "ssh.keys_elsewhere",
            Self::KeysOff => "ssh.keys_off",
            Self::Administrator => "ssh.administrator",
            Self::NotInGroup(_) => "ssh.not_in_group",
            Self::NoHostKey => "ssh.no_host_key",
            Self::BadKey => "ssh.bad_key",
            Self::Busy => "ssh.busy",
            Self::Command(_) => "ssh.command",
            Self::OtherUser => "ssh.other_user",
            Self::Gone => "ssh.gone",
            Self::NoClient => "ssh.no_client",
            Self::Refused(_) => "ssh.refused",
            Self::Closed { .. } => "ssh.closed",
            Self::Failed(_) => "ssh.failed",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Away(_) => "it is off, asleep, or on another network",
            Self::Here => "SSH is for another machine",
            Self::NoServer { .. } => "the server is off, not installed, or uses another port",
            Self::NotAllowed(_) => "you say yes to this once for each machine",
            Self::Paused(_) => "a machine that somebody took could have changed the PIN",
            Self::NoPin => "without one, every program could open your machines",
            Self::WrongPin => "each machine checks the PIN itself",
            Self::PinWait(_) => "there were too many wrong PINs",
            Self::Managed(_) => {
                "the file is a link or read-only, as with Nix or a dotfiles program"
            }
            Self::KeysElsewhere(_) => {
                "its settings name another file than `~/.ssh/authorized_keys`"
            }
            Self::KeysOff => "its settings have `PubkeyAuthentication no`",
            Self::Administrator => {
                "Windows keeps their keys in one file for all administrators, and murmur does not \
                 change that"
            }
            Self::NotInGroup(_) => "Remote Login lets only the users in its list in",
            Self::NoHostKey => "without that, somebody else could pose as it",
            Self::BadKey => "murmur takes only ed25519 keys that it made for one connection",
            Self::Busy => "too many connections or commands are open there",
            Self::Command(_) => "you must be able to see all of a command before you allow it",
            Self::OtherUser => "the command would run with other rights than you were shown",
            Self::Gone => "results are kept for one hour, and end when murmur restarts there",
            Self::NoClient => "murmur uses the `ssh` program of the system",
            Self::Refused(_) => "a setting of the server, such as `AllowUsers`, can keep you out",
            Self::Closed { .. } => "a firewall stops it, or the server listens elsewhere",
            Self::Failed(_) => "the reason above is all that is known",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NoServer { system, .. } => {
                return format!(
                    "{}; for another port, run `murmur ssh MACHINE --allow --port NUMBER`",
                    server_steps(system)
                );
            }
            Self::NotAllowed(machine) => {
                return format!("run `murmur ssh {machine} --allow`");
            }
            Self::Paused(machine) => {
                return format!(
                    "run `murmur ssh {machine} --allow` and give the old PIN too, or run it on \
                     that machine"
                );
            }
            Self::Away(_) => "turn it on, then look at `murmur machines`",
            Self::Here => "name another machine; `murmur machines` lists them",
            Self::NoPin => "run `murmur pin set`, then try again",
            Self::WrongPin => "try again with the PIN of this room",
            Self::PinWait(_) => "wait, then try again",
            Self::Managed(_) => {
                "add a key of your own with that program; `murmur ssh` then uses your own setup"
            }
            Self::KeysElsewhere(_) | Self::KeysOff => {
                "set up SSH for that machine yourself; `murmur ssh` then uses your own setup"
            }
            Self::Administrator => {
                "add a key of your own to `administrators_authorized_keys`, or use a standard user"
            }
            Self::NotInGroup(_) => {
                "add the user in System Settings > General > Sharing > Remote Login"
            }
            Self::NoHostKey => "restart the SSH server there, then try again",
            Self::BadKey => "update murmur on both machines, then try again",
            Self::Busy => "wait a minute, then try again",
            Self::Command(_) => "write it in plain characters, in at most 4000 of them",
            Self::OtherUser => "ask for the command again",
            Self::Gone => "ask for the command again if it is safe to run it twice",
            Self::NoClient => {
                "install the OpenSSH client; on Windows it is in Settings > System > Optional \
                 features"
            }
            Self::Refused(_) => "look at the log of the SSH server on that machine",
            Self::Closed { .. } => "allow the port in the firewall of that machine",
            Self::Failed(_) => "try again; if it repeats, run `murmur doctor` on both machines",
        }
        .into()
    }
}
