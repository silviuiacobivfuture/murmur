use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "view.io",
        "murmur could not read a file to show it.",
        &["Try again.", "If it repeats, run `murmur doctor`."],
    ),
    entry(
        "view.no_page",
        "The file has no page with this number.",
        &["Open the file again."],
    ),
    entry(
        "view.protected",
        "The file opens only with a password, and murmur does not ask for it.",
        &["Save the file, and open it in another program."],
    ),
    entry(
        "view.too_large",
        "The file is larger than 32 MB, or has too much in it.",
        &["Save the file, and open it in another program."],
    ),
    entry(
        "view.too_slow",
        "murmur stopped after 10 seconds, because the file needs too much work.",
        &[
            "Try again if the computer was busy.",
            "Save the file, and open it in another program.",
        ],
    ),
    entry(
        "view.unreadable",
        "The file is damaged, or has something that murmur does not know.",
        &[
            "Save the file, and open it in another program.",
            "Ask the sender to send it again.",
        ],
    ),
];
