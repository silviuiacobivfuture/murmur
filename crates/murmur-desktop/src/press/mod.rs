//! Presses the keys for copy and paste in the window with the focus, so that one key of
//! murmur is enough. It never presses anything while the Human still holds a key, and it
//! never leaves a key pressed.

// Only X11 can press keys so far.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod programs;
#[cfg(target_os = "linux")]
mod x11;

use std::{
    fmt, thread,
    time::{Duration, Instant},
};

pub use programs::Kind;

/// How long the Human may still hold the keys of the hotkey.
const RELEASE: Duration = Duration::from_secs(3);
const LOOK: Duration = Duration::from_millis(10);

/// The window with the focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Focus {
    /// Tells it from other windows while it is open.
    id: u64,
    /// The name of its program, for the log.
    pub program: String,
    pub kind: Kind,
}

/// What to press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Copy,
    Paste,
}

/// Why no key was pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unpressed {
    /// This desktop lets no program press keys.
    Impossible,
    /// No window has the focus.
    NoFocus,
    /// Another window has the focus now.
    Moved,
    /// The Human held the keys for too long.
    Held,
    Failed(String),
}

impl Unpressed {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Impossible => "press.impossible",
            Self::NoFocus => "press.no_focus",
            Self::Moved => "press.moved",
            Self::Held => "press.held",
            Self::Failed(_) => "press.failed",
        }
    }
}

/// One sentence for the Human.
impl fmt::Display for Unpressed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Impossible => "This desktop does not let murmur press keys.",
            Self::NoFocus => "No window was in front.",
            Self::Moved => "Another window is in front now.",
            Self::Held => "You held the keys for too long.",
            Self::Failed(_) => "murmur could not press the keys.",
        })
    }
}

impl Focus {
    /// The keys that paste in this window.
    pub fn paste_keys(&self) -> &'static str {
        match self.kind {
            _ if cfg!(target_os = "macos") => "Cmd+V",
            Kind::Terminal => "Ctrl+Shift+V",
            Kind::OldTerminal | Kind::Editor => "Shift+Insert",
            Kind::Files | Kind::Other => "Ctrl+V",
        }
    }

    /// Whether the keys for copy do nothing else there. On Linux, Ctrl+C stops programs, and
    /// what is marked can be read without a key.
    pub fn can_press_copy(&self) -> bool {
        self.kind == Kind::Files
    }
}

/// `display` selects an X display; `None` uses the desktop's own one.
pub fn focus(display: Option<&str>) -> Result<Focus, Unpressed> {
    #[cfg(target_os = "linux")]
    if display.is_some() || !is_on_wayland() {
        return x11::focus(display);
    }
    let _ = display;
    Err(Unpressed::Impossible)
}

/// Waits until no key is held, then presses the keys if `focus` still has the focus.
pub fn press(display: Option<&str>, focus: &Focus, act: Act) -> Result<(), Unpressed> {
    #[cfg(target_os = "linux")]
    if display.is_some() || !is_on_wayland() {
        return x11::press(display, focus, act);
    }
    let _ = (display, focus, act);
    Err(Unpressed::Impossible)
}

#[cfg(target_os = "linux")]
fn is_on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
}

/// Which keys are down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Down {
    Nothing,
    /// Some key that changes no other one. It may be stuck, or of another device.
    Plain,
    Modifier,
}

fn wait_for_release(
    limit: Duration,
    mut down: impl FnMut() -> Result<Down, Unpressed>,
) -> Result<(), Unpressed> {
    let begun = Instant::now();
    loop {
        match down()? {
            Down::Nothing => return Ok(()),
            _ if begun.elapsed() < limit => thread::sleep(LOOK),
            Down::Plain => return Ok(()),
            Down::Modifier => return Err(Unpressed::Held),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_pressed_while_a_modifier_is_held() {
        let brief = Duration::from_millis(30);
        let always = |down| move || Ok(down);
        assert_eq!(wait_for_release(brief, always(Down::Nothing)), Ok(()));
        // A key that is stuck must not make it useless.
        assert_eq!(wait_for_release(brief, always(Down::Plain)), Ok(()));
        let held = wait_for_release(brief, always(Down::Modifier));
        assert_eq!(held, Err(Unpressed::Held));
        let mut left = 3;
        let released = wait_for_release(RELEASE, || {
            left -= 1;
            Ok(if left > 0 {
                Down::Modifier
            } else {
                Down::Nothing
            })
        });
        assert_eq!((released, left), (Ok(()), 0));
    }
}
