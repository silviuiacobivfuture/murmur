//! The background service: links to other machines and the local API.

// Helpers of the tests outside name this crate as others do.
#[cfg(test)]
extern crate self as murmur_daemon;

mod agents;
mod asks;
mod changes;
mod clients;
mod clipboard;
mod defaults;
mod dial;
mod dialogs;
mod dispatch;
mod door;
mod error;
mod exchange;
mod files;
mod find;
mod fleet;
mod guard;
mod handover;
mod hold;
mod host;
mod house;
mod hub;
mod inbox;
mod invite;
mod join;
mod lines;
mod link;
mod main_role;
mod nets;
mod network;
mod news;
mod permission;
mod phones;
mod plane;
mod presence;
mod preview;
mod profile;
mod relay;
mod requests;
mod route;
mod serve;
mod shared;
mod slots;
mod start;
mod status;
mod takeover;
mod tasks;
mod timing;
mod upkeep;
mod versions;
mod web;
mod work;

pub use clipboard::ClipboardError;
pub use error::{DaemonError, DefaultsError, RoleError, RouteError, StartError, WorkError};
pub use fleet::Updater;
pub use invite::InvitationError;
pub use network::{Network, PORT};
pub use news::Checker;
pub use plane::PlaneProblem;
pub use serve::{Config, run};
pub use start::{FindClaude, NOT_INHERITED, Starter};
pub use timing::{PlaneTiming, Timing};
pub use versions::VERSION;
