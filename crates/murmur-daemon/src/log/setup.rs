//! What setup met. In a terminal it can run before murmur does, so it leaves names in a file
//! of the data folder. Only names that murmur knows become a record, with its own words.

use std::{
    fs::{self, File},
    io::Read,
};

use murmur_proto::{LogPart, SETUP_LOG, SetupState};

use super::{Journal, record};

/// Nobody gets further in one setup.
const MOST: u64 = 16 * 1024;

impl Journal {
    pub(crate) fn setup(&self, state: SetupState) {
        let words = state.words();
        let mut record = record(
            state.level(),
            LogPart::Murmur,
            format!("Setup: {}", words.what.trim_end_matches('.')),
        );
        record.why = words.why.trim_end_matches('.').into();
        record.fix = words.fix.trim_end_matches('.').into();
        self.write(record.about(&format!("setup:{}", state.name())));
    }

    /// Takes what setup left. Without the file there is nothing to say.
    pub(crate) fn take_setup(&self) {
        let Some(folder) = self.folder.parent() else {
            return;
        };
        let (left, taken) = (folder.join(SETUP_LOG), folder.join("setup-log.taken"));
        // What comes meanwhile goes into a new one.
        if fs::rename(left, &taken).is_err() {
            return;
        }
        let mut text = Vec::new();
        if let Ok(file) = File::open(&taken) {
            let _ = file.take(MOST).read_to_end(&mut text);
        }
        let _ = fs::remove_file(&taken);
        let text = String::from_utf8_lossy(&text);
        let mut last = None;
        for state in text.lines().filter_map(SetupState::named) {
            if last.replace(state) != Some(state) {
                self.setup(state);
            }
        }
    }
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
