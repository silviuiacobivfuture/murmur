//! Whether i3 uses the file that murmur wrote. A file alone sets no key: i3
//! reads it when it starts and when it is told to reload.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::generated_file;
use crate::files;

/// i3's own answer about its config, since version 4.20.
#[derive(Deserialize)]
struct Loaded {
    included_configs: Vec<Included>,
}

#[derive(Deserialize)]
struct Included {
    path: PathBuf,
    raw_contents: String,
}

/// `answer` is what `i3-msg -r -t get_config` prints. `None` if it says nothing
/// about included files, or if there is no file of murmur's.
pub fn is_loaded(config: &Path, answer: &[u8]) -> Option<bool> {
    let written = files::read(&generated_file(config)).ok()??;
    let written = String::from_utf8(written).ok()?;
    let loaded: Loaded = serde_json::from_slice(answer).ok()?;
    let same = |file: &Included| file.raw_contents.trim_end() == written.trim_end();
    Some(loaded.included_configs.iter().any(same))
}

/// Whether the i3 that gave this answer runs with this config.
pub fn belongs_to(config: &Path, answer: &[u8]) -> bool {
    let loaded = serde_json::from_slice::<Loaded>(answer);
    let first = loaded
        .ok()
        .and_then(|it| it.included_configs.into_iter().next());
    first.is_some_and(|file| file.path == config)
}
