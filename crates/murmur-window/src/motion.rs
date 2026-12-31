//! Whether the system asks for less motion. The toolkit of the window does not know it,
//! so the desktop is asked once, when the window opens.

use std::{
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

static IS_STILL: AtomicBool = AtomicBool::new(false);

/// What says it, and the answer that means less motion.
#[cfg(target_os = "macos")]
const ASKED: (&str, &[&str], &str) = (
    "defaults",
    &["read", "com.apple.universalaccess", "reduceMotion"],
    "1",
);
#[cfg(not(target_os = "macos"))]
const ASKED: (&str, &[&str], &str) = (
    "gsettings",
    &["get", "org.gnome.desktop.interface", "enable-animations"],
    "false",
);

/// Nobody waits for the answer. Without one, a message still moves along its line.
pub fn learn() {
    let ask = || {
        let (program, arguments, still) = ASKED;
        let Ok(answer) = Command::new(program).args(arguments).output() else {
            return;
        };
        let answer = String::from_utf8_lossy(&answer.stdout);
        IS_STILL.store(answer.trim() == still, Ordering::Relaxed);
    };
    drop(std::thread::Builder::new().name("motion".into()).spawn(ask));
}

pub fn is_still() -> bool {
    IS_STILL.load(Ordering::Relaxed)
}
