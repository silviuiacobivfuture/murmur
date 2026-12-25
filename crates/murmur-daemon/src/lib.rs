//! The background service: links to other machines and the local API.

mod dial;
mod door;
mod error;
mod exchange;
mod files;
mod fleet;
mod guard;
mod handover;
mod hold;
mod host;
mod hub;
mod join;
mod link;
mod nets;
mod network;
mod preview;
mod profile;
mod relay;
mod requests;
mod serve;
mod shared;
mod slots;
mod status;
mod upkeep;
mod web;

pub use error::DaemonError;
pub use fleet::Updater;
pub use network::{Network, PORT};
pub use serve::{Config, run};
