//! Finds this user's machines on a Tailscale or Headscale tailnet. Uses only the
//! local `tailscale` client, so the coordination server does not matter.

mod client;
mod error;
mod login;
mod profiles;
#[cfg(unix)]
#[cfg(test)]
mod stand_in;
mod status;
mod when;

pub use client::Client;
pub use error::TailnetError;
pub use login::{Login, Progress};
pub use profiles::{Profile, TAILSCALE_SERVER, server_address};
pub use status::{Node, Status};
