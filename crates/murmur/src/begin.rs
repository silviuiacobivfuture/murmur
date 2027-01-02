//! What the daemon needs to start a Claude on this machine.

use std::{path::PathBuf, sync::Arc};

use murmur_daemon::{Starter, claude_around};

/// In a window it can start everywhere. Without one only where that is proven. On a
/// Mac, the login is in the Keychain and launchd may end the Claude together with
/// murmur. On Windows, not even the hooks of such a Claude were tried. Without
/// systemd, nothing keeps it running when murmur ends.
pub fn starter() -> Option<Starter> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut found = std::env::split_paths(&path).map(|folder| folder.join("systemd-run"));
    let is_systemd = cfg!(target_os = "linux") && PathBuf::from("/run/systemd/system").is_dir();
    let systemd_run = found.find(|program| is_systemd && program.is_file());
    Some(Starter {
        find: Arc::new(murmur_agent::find_thoroughly),
        has_plugin: Arc::new(murmur_agent::is_plugin_installed),
        trusted: Arc::new(murmur_agent::trusted_folders),
        recent: Arc::new(murmur_agent::recent_folders),
        around: claude_around(),
        home: std::env::home_dir(),
        murmur: std::env::current_exe().ok()?,
        background: systemd_run.is_some(),
        systemd_run,
    })
}
