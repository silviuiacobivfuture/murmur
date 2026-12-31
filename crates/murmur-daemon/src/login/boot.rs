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

/// When it started, by its clock, and how long it runs already, both in milliseconds. Windows
/// has no mark of a start.
#[cfg(windows)]
pub(super) fn id() -> Option<String> {
    let runs = winsafe::GetTickCount64();
    let began = crate::hub::now().checked_sub(runs)?;
    Some(format!("{began} {runs}"))
}

/// Whether both are of one start.
pub(super) fn is_same(before: &str, now: &str) -> bool {
    match cfg!(windows) {
        true => is_near(before, now),
        false => before == now,
    }
}

/// A clock that is set changes the start that is worked out from it by as much.
const CLOCK_MOVES: u64 = 2 * 60 * 1000;

/// A later start is later by at least the time that the computer ran before. So a smaller
/// difference comes from the clock.
fn is_near(before: &str, now: &str) -> bool {
    let parts = |id: &str| -> Option<(u64, u64)> {
        let (began, runs) = id.split_once(' ')?;
        Some((began.parse().ok()?, runs.parse().ok()?))
    };
    let (Some((began, ran)), Some((begins, runs))) = (parts(before), parts(now)) else {
        return false;
    };
    runs >= ran && began.abs_diff(begins) < CLOCK_MOVES.min(ran)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 60 * 60 * 1000;

    #[test]
    fn a_clock_that_moves_a_little_is_no_restart() {
        let mark = |began: u64, runs: u64| format!("{} {runs}", 1000 * HOUR + began);
        let before = mark(0, HOUR);
        assert!(is_near(&before, &mark(0, HOUR)));
        assert!(is_near(&before, &mark(30_000, 9 * HOUR)));
        // Started again after an hour, and used for longer than before.
        assert!(!is_near(&before, &mark(HOUR + 20_000, 2 * HOUR)));
        // It runs for a shorter time than before, whatever the clock says.
        assert!(!is_near(&before, &mark(0, HOUR - 1)));
        // Started again after half a minute.
        assert!(!is_near(&mark(0, 30_000), &mark(31_000, 40_000)));
        assert!(!is_near("", &before) && !is_near(&before, "x y"));
    }
}
