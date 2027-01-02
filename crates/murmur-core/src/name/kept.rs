//! Names that are kept for somebody, and what looks like them.

/// The names that only the lead of a room can have.
pub const RESERVED: [&str; 2] = ["lead", "orchestrator"];

/// Whether a name is one of [`RESERVED`] or looks like it, such as `1ead`.
pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&plain(name).as_str())
}

/// Whether a name is murmur's own or looks like it, such as `rnurrnur`.
pub fn is_murmurs(name: &str) -> bool {
    plain(name).replace("rn", "m") == "murmur"
}

/// Whether a name is the one of the person who decides, or looks like it.
pub fn is_humans(name: &str) -> bool {
    plain(name).replace("rn", "m") == "human"
}

/// Whether a name is the one of the router, which is in no room, or looks like it.
pub fn is_routers(name: &str) -> bool {
    plain(name) == "router"
}

/// A name as it is read at a glance.
fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '-')
        .map(|c| match c {
            '0' => 'o',
            '1' => 'l',
            '3' => 'e',
            '4' => 'a',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}
