//! What the daemon needs to start a Claude that has no terminal.

use std::{path::PathBuf, sync::Arc};

use murmur_daemon::Starter;

/// `None` where that is not proven. On a Mac, the login is in the Keychain and
/// launchd may end the Claude together with murmur. On Windows, not even the
/// hooks of such a Claude were tried. Without systemd, nothing keeps it running
/// when murmur ends.
pub fn starter() -> Option<Starter> {
    if !cfg!(target_os = "linux") || !PathBuf::from("/run/systemd/system").is_dir() {
        return None;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut found = std::env::split_paths(&path).map(|folder| folder.join("systemd-run"));
    Some(Starter {
        find: Arc::new(murmur_agent::find_thoroughly),
        has_plugin: Arc::new(murmur_agent::is_plugin_installed),
        trusted: Arc::new(murmur_agent::trusted_folders),
        murmur: std::env::current_exe().ok()?,
        systemd_run: Some(found.find(|program| program.is_file())?),
    })
}
