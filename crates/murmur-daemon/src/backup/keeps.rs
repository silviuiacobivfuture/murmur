//! What of a machine goes into a backup, and what of that a restore takes.
//!
//! No private key is in a backup: not `machine.key`, and not the key of a store. So a
//! restored machine always has a new identity, and the same one cannot be alive twice.

use crate::profile::{CONTEXTS, DEFAULTS, PAGE_OFF, ROUTER, WARNINGS};

/// Files that belong to the machine and to no room, and what they are for people.
pub(super) const MACHINE: [(&str, &str); 6] = [
    (DEFAULTS, "what new rooms get"),
    (ROUTER, "who chooses the agent for a message"),
    (CONTEXTS, "the text for all agents"),
    (WARNINGS, "when this machine warns"),
    (crate::sounds::FILE, "how loud the sounds are"),
    (PAGE_OFF, "whether the web page is off"),
];

/// Settings of a room that are about the machine of before: where others are, who is logged
/// in, who tried a PIN, and what others may do here.
const NOT_IN_ROOM: [&str; 31] = [
    "addresses",
    "control_yes",
    "dialogs",
    "door_tried",
    "far_control_pin_attempts",
    "far_password_attempts",
    "far_ssh_pin_attempts",
    "far_start_pin_attempts",
    "first_lead",
    "has_page",
    "home_debt",
    "invitations",
    "logins",
    "own_rooms",
    "own_tickets",
    "page_debt",
    "page_stands_in",
    "page_was_here",
    "passes_used",
    "password_counted",
    "password_forgotten",
    "password_stopped",
    "phone_app",
    "pin_attempts",
    "reset_attempts",
    "ssh_port",
    "ssh_yes",
    "start_yes",
    "started",
    "started_windows",
    "waited",
];

/// What checks the password in a room. If this machine has a group, its one counts.
pub(super) const PASSWORD: [&str; 4] = [
    "verifier",
    "password_proven",
    "password_key",
    "password_unproven",
];

/// All that a new group gets from the one of before. Who is in which room is not in it, and
/// neither is a new password that waits for its day.
const IN_GROUP: [&str; 11] = [
    "log_closed",
    "password_changes",
    "password_from",
    "password_key",
    "password_proven",
    "password_unproven",
    "passwords_before",
    "plane_accounts",
    "start_windows",
    "start_windows_here",
    "verifier",
];

pub(super) fn in_room(name: &str) -> bool {
    !NOT_IN_ROOM.contains(&name)
}

pub(super) fn in_group(name: &str) -> bool {
    IN_GROUP.contains(&name)
}

/// Groups that come from one another begin with the same 8 bytes. So a machine that is
/// restored finds those of before, and also one that was restored from the same backup.
const LINE: usize = 8;

pub(super) fn is_of_line(one: &[u8; 16], other: &[u8; 16]) -> bool {
    one[..LINE] == other[..LINE]
}

/// The ID of a group that goes on from another one. It is a new one, so a machine of before
/// that is found later can log in here.
pub(super) fn next_group(before: &[u8; 16], random: [u8; 16]) -> [u8; 16] {
    let mut id = random;
    id[..LINE].copy_from_slice(&before[..LINE]);
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_others_may_do_here_does_not_come_back() {
        for name in [
            "ssh_yes",
            "start_yes",
            "control_yes",
            "logins",
            "invitations",
        ] {
            assert!(!in_room(name), "{name}");
        }
        // An entry that was carried out must not be carried out again.
        for name in ["obeyed", "agents", "pin", "verifier", "invitations_used"] {
            assert!(in_room(name), "{name}");
        }
        for name in [
            "own_rooms",
            "own_tickets",
            "logins",
            "password_forgotten",
            "?",
        ] {
            assert!(!in_group(name), "{name}");
        }
    }

    #[test]
    fn a_group_that_goes_on_is_found_and_is_another_one() {
        let (first, second) = (next_group(&[1; 16], [2; 16]), next_group(&[1; 16], [3; 16]));
        assert!(first != [1; 16] && first != second);
        assert!(is_of_line(&first, &second) && is_of_line(&first, &[1; 16]));
        assert!(!is_of_line(&first, &[4; 16]));
    }
}
