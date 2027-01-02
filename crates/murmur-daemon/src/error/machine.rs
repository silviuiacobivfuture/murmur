//! What can go wrong with what a machine tells about itself, and what it warns of.

use std::fmt;

use murmur_core::{Diagnostic, Label};
use murmur_proto::{Warning, WarningKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineError {
    PinNeeded,
    Outdated(Label),
    Away(Label),
    NotYours(Label),
    /// Too many machines watch this one.
    Busy,
    Silent,
    ScanRuns,
    NoFolder,
    NotHere,
    NoResult,
    /// A notice, with the name of the machine.
    Warns(Label, Warning),
}

impl MachineError {
    /// Code, message, reason and fix.
    fn parts(&self) -> (&'static str, String, &'static str, &'static str) {
        match self {
            Self::PinNeeded => (
                "machine.pin_needed",
                "a look at the disk of another machine needs a PIN".into(),
                "names of files can say much, and only a PIN shows that it is you",
                "run `murmur pin set`",
            ),
            Self::Outdated(name) => (
                "machine.outdated",
                format!("murmur on {name} is too old for this"),
                "it cannot tell about itself",
                "run `murmur update --everywhere`",
            ),
            Self::Away(name) => (
                "machine.away",
                format!("{name} cannot be reached"),
                "each machine measures itself, and only when you look",
                "switch it on, then try again",
            ),
            Self::NotYours(name) => (
                "machine.not_yours",
                format!("{name} belongs to another Human"),
                "only its owner can see what it is and what it does",
                "run `murmur machines` to see which are yours",
            ),
            Self::Busy => (
                "machine.busy",
                "too many views watch this machine".into(),
                "it answers 16 of each other machine at once",
                "close another view, then try again",
            ),
            Self::Silent => (
                "machine.silent",
                "the machine did not measure itself in time".into(),
                "it is very busy, or it just woke up",
                "try again",
            ),
            Self::ScanRuns => (
                "disk.scan_runs",
                "a scan runs on this machine already".into(),
                "two at once would only make both slow",
                "wait for it, or run `murmur machines disk --stop`",
            ),
            Self::NoFolder => (
                "disk.no_folder",
                "there is no such folder on this machine".into(),
                "murmur looks for a full path, such as /home/ann",
                "run `murmur machines show` to see the disks",
            ),
            Self::NotHere => (
                "disk.not_here",
                "this folder is not on a disk of this machine".into(),
                "it is on a network drive, or the system only shows it",
                "scan it on the machine that has the disk",
            ),
            Self::NoResult => (
                "disk.no_result",
                "there is no result for this folder".into(),
                "it was not scanned, or it is too small to be kept",
                "scan this folder itself",
            ),
            Self::Warns(name, warning) => {
                let what = warning.on(name.as_str());
                match warning.kind {
                    WarningKind::DiskFull => (
                        "machine.disk_full",
                        what,
                        "programs fail when they cannot write",
                        "run `murmur machines disk` to see what fills it",
                    ),
                    WarningKind::TooHot => (
                        "machine.too_hot",
                        what,
                        "it was so for 3 minutes. The machine can become slow or switch itself off",
                        "close programs that work hard, and keep its air openings free. \
                         `murmur machines show` names the busy programs",
                    ),
                    WarningKind::NoNotices => (
                        "machine.no_notices",
                        what,
                        "murmur tried it there, and no program showed the notification",
                        "run `murmur doctor` on that machine. It names what is missing",
                    ),
                    WarningKind::MemoryShort | WarningKind::Other => (
                        "machine.memory_short",
                        what,
                        "it becomes slow, or the system ends programs",
                        "close programs. `murmur machines show` names the largest",
                    ),
                }
            }
        }
    }
}

impl fmt::Display for MachineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.parts().1)
    }
}

impl std::error::Error for MachineError {}

impl Diagnostic for MachineError {
    fn code(&self) -> &'static str {
        self.parts().0
    }

    fn why(&self) -> String {
        self.parts().2.into()
    }

    fn fix(&self) -> String {
        self.parts().3.into()
    }
}
