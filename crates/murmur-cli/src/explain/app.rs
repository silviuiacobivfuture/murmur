//! Codes of phones that have a key of their own.

use super::{Explanation, entry};

const AGAIN: &str = "If this repeats, pair the device again with `murmur web pair`.";

pub const ENTRIES: &[Explanation] = &[
    entry(
        "web.key_known",
        "The device wants to use a new key, but this machine knows another key for it. A device gets its key only once.",
        &[
            "Pair the device again with `murmur web pair`.",
            "Remove the old entry with `murmur web revoke <device>`.",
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
