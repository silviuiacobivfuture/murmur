//! Why an agent did not start.

use murmur_proto::Failure;

use super::failure;

pub fn no_claude() -> Failure {
    failure(
        "start.claude_missing",
        "Claude Code is not installed on this machine",
        "murmur found no program called claude",
        "install it from claude.com, then try again",
    )
}

pub fn no_screen() -> Failure {
    failure(
        "start.no_desktop",
        "no window can open on this machine",
        "nobody is signed in at its screen",
        "start the agent without a window",
    )
}

pub fn no_folder() -> Failure {
    failure(
        "start.folder",
        "the folder /home/dev/projects/shop is not there",
        "it was moved or removed",
        "choose another folder, or let murmur make it",
    )
}

pub fn not_signed_in() -> Failure {
    failure(
        "start.not_logged_in",
        "Claude Code is not signed in on this machine",
        "it asked for an account in its window",
        "sign in there, then try again",
    )
}

pub fn trust() -> Failure {
    failure(
        "start.trust",
        "Claude asks in its window if you trust the folder",
        "it was not used there before",
        "answer it at the machine",
    )
}
