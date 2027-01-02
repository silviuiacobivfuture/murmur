//! What the window keeps between two starts.

use std::path::PathBuf;

use murmur_proto::Failure;

use super::App;
use crate::text;

impl App {
    pub(crate) fn save_folder(&self) -> PathBuf {
        self.prefs
            .folder
            .clone()
            .unwrap_or_else(|| self.options.downloads.clone())
    }

    pub(crate) fn save_prefs(&mut self) {
        let Some(path) = &self.options.preferences else {
            return;
        };
        if let Err(error) = self.prefs.save(path) {
            self.notices.problem(
                "Your window settings apply now but were not saved".into(),
                Failure {
                    code: "window.preferences".into(),
                    message: "the settings file could not be written".into(),
                    why: error.to_string(),
                    fix: format!(
                        "check that you can write to {}",
                        text::one_line(&path.display().to_string(), 200)
                    ),
                },
            );
        }
    }
}
