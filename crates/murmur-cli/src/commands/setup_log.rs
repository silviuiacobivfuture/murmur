//! What setup met, for the log of murmur. The daemon may not run yet, so this leaves the
//! names of the states in a file that it takes when it starts or looks again.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
};

use murmur_proto::{SETUP_LOG, SetupState};

use crate::Env;

/// Nothing depends on it, so setup goes on without it.
pub fn met(env: &Env, state: SetupState) {
    let _ = add(&env.data, state);
}

fn add(folder: &Path, state: SetupState) -> io::Result<()> {
    if !folder.exists() {
        fs::create_dir_all(folder)?;
        // As the daemon makes it: later the key of the room is in it.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        }
    }
    let path = folder.join(SETUP_LOG);
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{}", state.name())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn each_state_is_one_line_in_a_folder_of_ones_own() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("murmur");
        for state in [SetupState::NoTailscale, SetupState::OnNet] {
            add(&folder, state).unwrap();
        }
        let text = fs::read_to_string(folder.join(SETUP_LOG)).unwrap();
        let states: Vec<_> = text.lines().map(SetupState::named).collect();
        assert_eq!(
            states,
            [Some(SetupState::NoTailscale), Some(SetupState::OnNet)]
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&folder).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }
}
