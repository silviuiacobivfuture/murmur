//! Domain types and rules for murmur. This crate performs no I/O.

mod address;
mod clock;
mod command;
mod error;
mod name;
mod policy;
mod popups;
pub mod quote;
mod secrets;
mod sounds;
mod sync;
mod text;

pub use address::{Address, Label, Recipient};
pub use clock::{Clock, Timestamp};
pub use command::{command_notes, command_problem, show_command};
pub use error::{CoreError, Diagnostic, render};
pub use name::{
    EVERYBODY, MAX_NAME, NameCheck, NameError, NameProblem, Named, RESERVED, check_name, free_name,
    is_humans, is_murmurs, is_reserved, is_routers, known_name, slug,
};
pub use policy::{Line, Policy, PolicySource, Resolved, Verdict, resolve};
pub use popups::Popups;
pub use secrets::has_secret;
pub use sounds::Sound;
pub use sync::{Entry, MachineId, Range, VersionVector};
pub use text::{answer_text, is_hidden};
