use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailnetError {
    NotInstalled,
    ServiceDown(String),
    NotConnected(String),
    TimedOut,
    Unreadable(String),
}

impl fmt::Display for TailnetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotInstalled => "Tailscale is not installed",
            Self::ServiceDown(_) => "the Tailscale service did not answer",
            Self::NotConnected(_) => "this machine is not connected to a tailnet",
            Self::TimedOut => "Tailscale took too long to answer",
            Self::Unreadable(_) => "Tailscale returned a status murmur cannot read",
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
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotInstalled => "the `tailscale` command was not found".into(),
            Self::ServiceDown(detail) | Self::Unreadable(detail) => detail.clone(),
            Self::NotConnected(state) => format!("its Tailscale state is {state}"),
            Self::TimedOut => "the Tailscale service may be stuck".into(),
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
        }
        .into()
    }
}
