//! Versions of murmur, and who reads its log.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "versions.differ",
        "The two machines have different versions of murmur, so work between them waits. They stay connected. Messages are delivered when both have the same version. Copying, starting an agent or moving a role is not possible until then.",
        &[
            "Update all of your machines with `murmur update --everywhere`.",
            "A machine of another Human can only be updated by them.",
        ],
    ),
    entry(
        "versions.not_released",
        "Another machine has a build of murmur that was never released, so this one cannot download it. It has the newest release already.",
        &[
            "Install the same build on this machine as well.",
            "Or run `murmur update --rollback` on the machine with that build. What waits is delivered then.",
        ],
    ),
    entry(
        "log.closed",
        "The Human has turned off that agents read the log of murmur. The same switch is for how the machines are.",
        &[
            "If you are the Human, `murmur logs` shows the log to you.",
            "To let your agents read it again, run `murmur logs --agents on`, or use the switch in Settings.",
        ],
    ),
];
