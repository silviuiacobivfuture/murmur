//! Tells whether the computer started again, which ends each login.

/// `None` where it cannot be told. Then no login outlives murmur itself.
#[cfg(target_os = "linux")]
pub(super) fn id() -> Option<String> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(id.trim().to_owned())
}

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) fn id() -> Option<String> {
    let mut ask = std::process::Command::new("/usr/sbin/sysctl");
    let output = ask
        .env_clear()
        .args(["-n", "kern.bootsessionuuid"])
        .output();
    let output = output.ok().filter(|output| output.status.success())?;
    let id = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!id.is_empty()).then_some(id)
}

#[cfg(windows)]
pub(super) fn id() -> Option<String> {
    None
}
