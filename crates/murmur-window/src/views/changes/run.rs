//! One command that an agent wants to run on a machine.

use murmur_core::Label;
use murmur_proto::{Change, ChangeInfo};

use super::Facts;
use crate::text;

pub fn is_run(info: &ChangeInfo) -> bool {
    matches!(info.change, Some(Change::Run { .. }))
}

pub(super) fn wish(info: &ChangeInfo) -> &'static str {
    match is_run(info) {
        true => "wants to run a command",
        false => "asks for a change",
    }
}

pub(super) fn facts(machine: &Label, command: &str, folder: Option<&str>, user: &str) -> Facts {
    let user = match user.is_empty() {
        true => "the user that runs murmur".into(),
        false => text::one_line(user, 60),
    };
    let folder = text::one_line(folder.unwrap_or("the home folder"), 200);
    let there = format!("as {user}, in {folder}");
    let means = format!("{machine} runs exactly this, once. The agent gets what it says.");
    Facts {
        command: Some(command.to_owned()),
        ..Facts::new(format!("One command on {machine}"), None, there).means(means)
    }
}
