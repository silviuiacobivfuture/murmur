//! What murmur did and what went wrong, kept on this machine for a while.
//!
//! Writing never holds up murmur: records go through a bounded queue to a thread of their
//! own. If the disk is too slow, some are left out, and the log says how many.
//!
//! It never has the text of messages, what was copied, or a secret. Whoever writes a
//! record has to see to that. File names are there, since no fault is found without them.

mod files;
mod queue;

pub use files::{Limits, RUN, Wanted, is_critical};
pub use queue::Log;
