//! What fills a disk of a machine, compiled into the binary. The page loads it once somebody
//! opens that tab of a machine.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module like that of `machines.rs`, which has to be there first.
pub(crate) const SCRIPT: &str = include_str!("../page/machine/disk.js");

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 16_000, "{} bytes", SERVED.len());
    }
}
