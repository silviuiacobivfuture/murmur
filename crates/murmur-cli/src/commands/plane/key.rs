//! The key of Plane, as the Human gives it. It is never on the command line, and only in
//! memory here.

use std::{fs::File, io::Read, path::Path};

use murmur_proto::Secret;

use crate::{CliError, Env};

pub const KEPT: &str = "It is kept encrypted on all your machines, and goes to each one that you add \
                        later. It never goes to a machine of somebody else. murmur never shows \
                        it again, and no agent gets it.";
pub const KEY_PAGE: &str = "settings/profile/api-tokens";
/// Longer than any key of Plane.
const MAX_KEY: u64 = 4096;

pub(super) fn typed_key(env: &mut Env) -> Result<Secret, CliError> {
    loop {
        let key = env.plane_key()?;
        if !key.0.is_empty() {
            return Ok(key);
        }
        env.note("Paste the key, or stop with Ctrl+C.");
    }
}

/// The first line of a file. Errors leave out the path: somebody may have pasted the
/// key itself there.
pub(super) fn key_in(env: &Env, path: &Path) -> Result<Secret, CliError> {
    let failed = |why: String| CliError::Usage {
        message: format!("the file with the key cannot be read: {why}"),
        fix: "give the path of a file that has only the key in it, or leave out --key-file and \
              paste the key when murmur asks"
            .into(),
    };
    let mut text = String::new();
    File::open(env.absolute(path))
        .and_then(|file| file.take(MAX_KEY).read_to_string(&mut text))
        .map_err(|error| failed(error.kind().to_string()))?;
    let key = text.lines().next().unwrap_or_default().trim();
    if key.is_empty() {
        return Err(failed("its first line is empty".into()));
    }
    Ok(Secret(key.into()))
}
