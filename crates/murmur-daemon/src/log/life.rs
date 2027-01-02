//! The records about starts and stops of murmur itself.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_log::{RUN, Wanted};
use murmur_proto::{LogLevel, LogPart, LogRecord, LogWanted, MAX_LOG};

use super::{Journal, record};
use crate::{hub::lock, vitals};

pub(crate) const STARTED: &str = "run:started";
pub(crate) const STOPPED: &str = "run:stopped";
/// The same while the computer shuts down.
pub(crate) const OFF: &str = "run:off";
/// What murmur found out later about an end without a stop.
pub(crate) const WHY: &str = "run:why";
const HOUR: u64 = 60 * 60 * 1000;

/// An end without a stop.
#[derive(Debug, Clone)]
pub(crate) struct Unclean {
    /// When the last record before it was written.
    pub(crate) last: u64,
    /// The computer itself started again since then.
    pub(crate) is_new_boot: bool,
    /// Where murmur failed, if it did.
    pub(crate) failed_at: Option<String>,
}

fn is_stop(record: &LogRecord) -> bool {
    matches!(record.about.as_str(), STOPPED | OFF)
}

impl Journal {
    /// Says too if murmur had no time to stop the last time.
    pub(crate) fn started(&self, version: &str) {
        let Some(log) = &self.log else { return };
        let last = |text: &str| {
            let found = log.read(&Wanted {
                text: text.into(),
                limit: 1,
                ..Wanted::default()
            });
            found.unwrap_or_default().pop()
        };
        let failed_at = vitals::failed_at(&self.folder);
        if last(RUN).is_some_and(|last| !is_stop(&last)) {
            let text = "murmur ended without a stop the last time: it or the computer failed";
            let at = last("").map_or(0, |last| last.at);
            *lock(&self.unclean) = Some(Unclean {
                last: at,
                is_new_boot: murmur_machine::booted().is_some_and(|booted| booted > at),
                failed_at,
            });
            self.write(record(LogLevel::Warning, LogPart::Murmur, text.into()));
        }
        // Before the start, since it happened before.
        self.take_setup();
        let text = format!("murmur {version} started");
        let started = record(LogLevel::Info, LogPart::Murmur, text);
        self.write(started.about(STARTED));
    }

    /// Written before the connections end, so that the others hear of it.
    pub(crate) fn stopped(&self, is_shutdown: bool) {
        let (text, about) = match is_shutdown {
            true => ("murmur stopped, because the computer shuts down", OFF),
            false => ("murmur stopped", STOPPED),
        };
        let stopped = record(LogLevel::Info, LogPart::Murmur, text.into());
        self.write(stopped.about(about));
        if let Some(log) = &self.log {
            log.flush();
        }
    }

    /// Takes it, since there is one answer to why.
    pub(crate) fn unclean(&self) -> Option<Unclean> {
        lock(&self.unclean).take()
    }

    /// How often murmur started on another machine without a stop before, in the last hour
    /// before it went.
    pub(crate) fn crashes(&self, machine: MachineId, left: u64) -> u32 {
        let found = self.copies.read(
            machine,
            &LogWanted {
                parts: vec![LogPart::Murmur],
                level: None,
                since: left.saturating_sub(HOUR),
                text: RUN.into(),
                limit: MAX_LOG,
                ..LogWanted::default()
            },
        );
        count_crashes(&found.unwrap_or_default())
    }
}

fn count_crashes(records: &[LogRecord]) -> u32 {
    let runs: Vec<_> = records.iter().filter(|one| one.about != WHY).collect();
    let is_crash = |pair: &&[&LogRecord]| pair[1].about == STARTED && !is_stop(pair[0]);
    u32::try_from(runs.windows(2).filter(is_crash).count()).unwrap_or(u32::MAX)
}

/// Shared by all clones of a journal.
pub(super) type Kept = Arc<std::sync::Mutex<Option<Unclean>>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_start_without_a_stop_before_counts() {
        let run = |about: &str| record(LogLevel::Info, LogPart::Murmur, String::new()).about(about);
        let count = |all: &[&str]| {
            let all: Vec<_> = all.iter().map(|about| run(about)).collect();
            count_crashes(&all)
        };
        assert_eq!(count(&[]), 0);
        assert_eq!(count(&[STARTED, STOPPED, STARTED, OFF, STARTED]), 0);
        assert_eq!(count(&[STARTED, STARTED, WHY, STARTED, STOPPED]), 2);
    }
}
