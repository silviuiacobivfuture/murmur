//! Codes of phones that have a key of their own.

use super::{Explanation, entry};

const AGAIN: &str =
    "If this repeats, sign the device out with `murmur web end <device>`. Then sign in again.";

pub const ENTRIES: &[Explanation] = &[
    entry(
        "web.key_known",
        "The device wants to use a new key, but this machine knows another key for it. A device gets its key only once.",
        &[
            "Sign in on the page again with the password of murmur.",
            "Remove the old entry with `murmur web end <device>`.",
        ],
    ),
    entry(
        "web.unsigned",
        "This device has a key, and it must sign each request with that key. The signature was missing, wrong, too old or already used.",
        &[
            "Reload the page.",
            "Make sure that the clocks of the device and of this machine are correct.",
            AGAIN,
        ],
    ),
];
