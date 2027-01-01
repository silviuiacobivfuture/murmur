//! How long ago somebody used the keyboard or the mouse. It is asked for when a sound is
//! due, so nothing runs in between.
//!
//! | System | From |
//! |---|---|
//! | Linux with X11 | the screen saver of the X server |
//! | GNOME on Wayland | its own service, which answers any program of the user |
//! | Other desktops on Wayland | nothing says it, so murmur's window counts |
//! | macOS | `ioreg`, which comes with it |
//! | Windows | `GetLastInputInfo` |

use std::time::Duration;

/// `None` if the system does not say. It can take a moment.
pub fn used() -> Option<Duration> {
    system()
}

#[cfg(target_os = "linux")]
fn system() -> Option<Duration> {
    // There the X server hears only of its own programs.
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()) {
        return gnome();
    }
    use x11rb::protocol::screensaver::ConnectionExt;
    let (connection, root) = crate::x11::connect(None).ok()?;
    let asked = connection.screensaver_query_info(root).ok()?;
    let millis = asked.reply().ok()?.ms_since_user_input;
    Some(Duration::from_millis(millis.into()))
}

#[cfg(target_os = "linux")]
fn gnome() -> Option<Duration> {
    const SERVICE: &str = "org.gnome.Mutter.IdleMonitor";
    const PATH: &str = "/org/gnome/Mutter/IdleMonitor/Core";
    let millis: u64 = zbus::block_on(async {
        let connection = zbus::connection::Builder::session()
            .method_timeout(Duration::from_millis(300))
            .build()
            .await?;
        let monitor = zbus::Proxy::new(&connection, SERVICE, PATH, SERVICE).await?;
        monitor.call("GetIdletime", &()).await
    })
    .ok()?;
    Some(Duration::from_millis(millis))
}

#[cfg(target_os = "macos")]
fn system() -> Option<Duration> {
    let mut ask = std::process::Command::new("/usr/sbin/ioreg");
    let ask = ask.args(["-r", "-d", "1", "-c", "IOHIDSystem"]).output();
    of_ioreg(&String::from_utf8_lossy(&ask.ok()?.stdout))
}

#[cfg(windows)]
fn system() -> Option<Duration> {
    let last = winsafe::GetLastInputInfo().ok()?.dwTime;
    // Both count since the start of the computer, and the first in only 32 bits.
    let now = winsafe::GetTickCount64() as u32;
    Some(Duration::from_millis(now.wrapping_sub(last).into()))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn system() -> Option<Duration> {
    None
}

/// A line such as `"HIDIdleTime" = 1234567890`, in nanoseconds.
#[cfg(any(target_os = "macos", test))]
fn of_ioreg(said: &str) -> Option<Duration> {
    let mut lines = said.lines();
    let line = lines.find_map(|line| line.split_once("\"HIDIdleTime\" = "))?;
    line.1.trim().parse().ok().map(Duration::from_nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_idle_time_of_a_mac_is_found_in_what_ioreg_says() {
        let said = "+-o IOHIDSystem  <class IOHIDSystem>\n    {\n      \
                    \"HIDScrollCountMaxTimeDeltaToSustain\" = 250\n      \
                    \"HIDIdleTime\" = 2500000000\n    }\n";
        assert_eq!(of_ioreg(said), Some(Duration::from_millis(2_500)));
        assert_eq!(of_ioreg("nothing"), None);
    }
}
