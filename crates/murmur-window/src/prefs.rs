//! The window's own settings. They are a convenience, so a missing or damaged
//! file means the defaults.

use std::path::{Path, PathBuf};

use eframe::egui::ThemePreference;
use murmur_proto::Failure;
use serde::{Deserialize, Serialize};

use crate::{app::App, text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    Dark,
    Light,
    System,
}

impl From<Look> for ThemePreference {
    fn from(look: Look) -> Self {
        match look {
            Look::Dark => Self::Dark,
            Look::Light => Self::Light,
            Look::System => Self::System,
        }
    }
}

/// Where the window opens. i3 decides about that itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    /// It floats in the middle of the screen, without a title bar.
    Middle,
    /// A pane at the right edge of the screen.
    Edge,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Look,
    pub layout: Layout,
    /// Where files are saved, if not the default.
    pub folder: Option<PathBuf>,
    /// Where the window opens, if the Human chose.
    pub at: Option<At>,
    /// Whether keys of one letter do something, if the Human chose.
    pub letters: Option<bool>,
    /// Whether the list of agents is by project instead of by machine.
    pub by_project: bool,
}

/// How the window is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Murmur,
    /// Several agents side by side, in panes.
    Herdr,
}

impl Prefs {
    pub fn at(&self) -> At {
        self.at.unwrap_or(match cfg!(target_os = "macos") {
            true => At::Middle,
            false => At::Edge,
        })
    }

    /// Off for those who speak to the computer instead of typing.
    pub fn has_letters(&self) -> bool {
        self.letters.unwrap_or(true)
    }

    pub fn load(path: Option<&Path>) -> Self {
        path.and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Replaces the file in one step, so a crash cannot leave half of it.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = path.with_extension("new");
        std::fs::write(&new, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(new, path)
    }
}

impl App {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_and_damage_is_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deep/window.json");
        let prefs = Prefs {
            theme: Look::Light,
            layout: Layout::Herdr,
            folder: Some("/tmp/x".into()),
            at: Some(At::Middle),
            letters: Some(false),
            by_project: true,
        };
        prefs.save(&path).unwrap();
        assert_eq!(Prefs::load(Some(&path)), prefs);
        std::fs::write(&path, "{").unwrap();
        assert_eq!(Prefs::load(Some(&path)), Prefs::default());
    }
}
