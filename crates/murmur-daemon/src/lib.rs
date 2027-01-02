//! The background service: links to other machines and the local API.

// Helpers of the tests outside name this crate as others do.
#[cfg(test)]
extern crate self as murmur_daemon;

mod agents;
mod around;
mod asks;
mod backup;
mod changes;
mod clients;
mod clipboard;
mod contexts;
mod control;
mod defaults;
mod dial;
mod dialogs;
mod dispatch;
mod door;
mod drive;
mod entering;
mod error;
mod exchange;
mod files;
mod find;
mod fleet;
mod guard;
mod guide;
mod handover;
mod hold;
mod host;
mod house;
mod hub;
mod human;
mod inbox;
mod invite;
mod join;
mod limits;
mod lines;
mod link;
mod log;
mod login;
mod machine;
mod members;
mod messages;
mod moving;
mod nets;
mod network;
mod news;
mod no_answer;
mod own;
mod page;
mod permission;
mod phones;
mod plane;
mod presence;
mod preview;
mod profile;
mod reach;
mod relay;
mod requests;
mod route;
mod router;
mod search;
mod seen;
mod serve;
mod shared;
mod slots;
mod sounds;
mod ssh;
mod start;
mod status;
mod subagents;
mod tasks;
mod tell;
mod timing;
mod trust;
mod upkeep;
mod versions;
mod vitals;
mod web;
mod work;

pub use clipboard::ClipboardError;
pub use control::Program;
pub use error::{
    AroundError, BackupError, ControlError, DaemonError, DefaultsError, DriveError, HelpError,
    MachineError, NetsError, OwnError, PageError, RoleError, RouteError, SoundError, StartError,
    WorkError,
};
pub use fleet::Updater;
pub use guide::FindTools;
pub use invite::InvitationError;
pub use login::{FindPlace, LoginError};
pub use moving::{MovingRecord, OldProgram, left_over};
pub use network::{Network, PORT};
pub use news::Checker;
pub use plane::PlaneProblem;
pub use serve::{Config, run};
pub use sounds::Speaker;
pub use ssh::TERMINAL_HELPER;
#[cfg(unix)]
pub use ssh::enter as enter_terminal;
pub use start::{FindClaude, NOT_INHERITED, Starter, claude_around};
pub use timing::{PlaneTiming, Timing};
pub use versions::VERSION;
pub use vitals::note_failures;
