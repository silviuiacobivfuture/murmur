use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailnetError {
    NotInstalled,
    ServiceDown(String),
    NotConnected(String),
    TimedOut,
    Unreadable(String),
    /// Only root, or the operator it names, may do this.
    Denied(String),
    TooOld(String),
    SwitchFailed(String),
    LoginFailed(String),
    LoginTimedOut,
    /// Stopped by the person at the terminal.
    LoginCancelled,
}

impl fmt::Display for TailnetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotInstalled => "Tailscale is not installed",
            Self::ServiceDown(_) => "the Tailscale service did not answer",
            Self::NotConnected(_) => "this machine is not connected to a tailnet",
            Self::TimedOut => "Tailscale took too long to answer",
            Self::Unreadable(_) => "Tailscale returned a status murmur cannot read",
            Self::Denied(_) => "Tailscale does not allow this account to do that",
            Self::TooOld(_) => "this version of Tailscale is too old for that",
            Self::SwitchFailed(_) => "Tailscale did not switch to the other network",
            Self::LoginFailed(_) => "Tailscale could not log in",
            Self::LoginTimedOut => "nobody finished the login in time",
            Self::LoginCancelled => "the login was stopped",
        })
    }
}

impl std::error::Error for TailnetError {}

impl Diagnostic for TailnetError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotInstalled => "tailnet.not_installed",
            Self::ServiceDown(_) => "tailnet.service_down",
            Self::NotConnected(_) => "tailnet.not_connected",
            Self::TimedOut => "tailnet.timed_out",
            Self::Unreadable(_) => "tailnet.unreadable",
            Self::Denied(_) => "tailnet.denied",
            Self::TooOld(_) => "tailnet.too_old",
            Self::SwitchFailed(_) => "tailnet.switch_failed",
            Self::LoginFailed(_) => "tailnet.login_failed",
            Self::LoginTimedOut => "tailnet.login_timed_out",
            Self::LoginCancelled => "tailnet.login_cancelled",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotInstalled => "the `tailscale` command was not found".into(),
            Self::ServiceDown(detail)
            | Self::Unreadable(detail)
            | Self::Denied(detail)
            | Self::TooOld(detail)
            | Self::SwitchFailed(detail)
            | Self::LoginFailed(detail) => detail.clone(),
            Self::NotConnected(state) => format!("its Tailscale state is {state}"),
            Self::TimedOut => "the Tailscale service may be stuck".into(),
            Self::LoginTimedOut => {
                "the address was not opened, or nobody has approved this machine yet".into()
            }
            Self::LoginCancelled => "it ended before the network accepted this machine".into(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::NotInstalled => "install it from https://tailscale.com/download",
            Self::ServiceDown(_) | Self::TimedOut => "restart the Tailscale service",
            Self::NotConnected(_) => {
                "run `tailscale up`; for Headscale add --login-server=<your server URL>"
            }
            Self::Unreadable(_) => "update Tailscale and murmur",
            Self::Denied(_) => "run `sudo tailscale set --operator=$USER` once, or do it as root",
            Self::TooOld(_) => "update Tailscale, then try again",
            Self::SwitchFailed(_) => "run `tailscale switch --list` to see the networks",
            Self::LoginFailed(_) | Self::LoginTimedOut | Self::LoginCancelled => {
                "run `murmur setup` to try again"
            }
        }
        .into()
    }
}
