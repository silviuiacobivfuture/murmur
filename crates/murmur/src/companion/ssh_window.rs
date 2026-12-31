//! Opens a terminal window that connects to another machine.
//!
//! The command line has the path of murmur, the ID of a room and the name of a
//! machine. None of them can hold a space or a quote.

use murmur_core::Label;
use murmur_proto::{Failure, SshProblem};

use super::terminal;

pub(super) fn open(room: &str, machine: &Label) {
    let machine = machine.to_string();
    let mut words = vec!["ssh", &machine, "--keep-open"];
    if !room.is_empty() {
        words.extend(["--room", room]);
    }
    if let Err(why) = terminal::run(&format!("ssh-{machine}"), &words) {
        super::show_problem(Failure::from(&SshProblem::Failed(why.to_string())));
    }
}
