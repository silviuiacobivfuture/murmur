//! Whether a problem that nobody asked about is a warning or a fault.

use super::NewsKind;

/// What a problem is that nobody asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    /// A machine warns of itself. Nothing failed, and it ends when it is better there.
    Warning,
    /// Something did not work, and has a fix.
    Fault,
}

impl ProblemKind {
    /// The one place that tells them apart. The page has the same codes.
    pub fn of(code: &str) -> Self {
        if code == "machine.no_notices" {
            return Self::Warning;
        }
        match NewsKind::of_problem(code) {
            NewsKind::DiskFull | NewsKind::TooHot | NewsKind::MemoryShort => Self::Warning,
            _ => Self::Fault,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_machine_says_of_itself_is_a_warning() {
        for code in [
            "machine.disk_full",
            "machine.too_hot",
            "machine.memory_short",
            "machine.no_notices",
        ] {
            assert_eq!(ProblemKind::of(code), ProblemKind::Warning, "{code}");
        }
        // The disk of murmur itself: something was refused.
        for code in ["store.disk_full", "machine.unknown", ""] {
            assert_eq!(ProblemKind::of(code), ProblemKind::Fault, "{code}");
        }
    }
}
