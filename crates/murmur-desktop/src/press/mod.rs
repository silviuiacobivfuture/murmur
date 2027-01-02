//! Presses the keys for copy and paste in the window with the focus, so that one key of
//! murmur is enough. It never presses anything while the Human still holds a key, and it
//! never leaves a key pressed.

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod front;
#[cfg(target_os = "macos")]
mod mac;
mod programs;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(windows)]
mod windows;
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
/// To press and release the keys takes no longer than this.
pub const PRESSING: Duration = Duration::from_millis(100);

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

/// A key, whatever its place on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Control,
    Shift,
    Command,
    Insert,
    C,
    V,
}

impl Key {
    fn name(self) -> &'static str {
        match self {
            Self::Control => "Ctrl",
            Self::Shift => "Shift",
            Self::Command => "Cmd",
            Self::Insert => "Insert",
            Self::C => "C",
            Self::V => "V",
        }
    }
}

/// What to press together, in this order. Ctrl+C is never among them for a terminal, since
/// it stops the program there.
fn keys(act: Act, kind: Kind) -> &'static [Key] {
    use Key::{C, Command, Control, Insert, Shift, V};
    match (act, kind) {
        (Act::Copy, _) if cfg!(target_os = "macos") => &[Command, C],
        (Act::Paste, _) if cfg!(target_os = "macos") => &[Command, V],
        (Act::Copy, Kind::Terminal) => &[Control, Shift, C],
        (Act::Paste, Kind::Terminal) => &[Control, Shift, V],
        (Act::Copy, Kind::OldTerminal | Kind::Editor) => &[Control, Insert],
        // A terminal in a web page would stop its program at Ctrl+C.
        (Act::Copy, Kind::OneFile) => &[Control, Insert],
        (Act::Paste, Kind::OldTerminal | Kind::Editor) => &[Shift, Insert],
        (Act::Copy, Kind::Files | Kind::TextOnly | Kind::Remote | Kind::Stream | Kind::Other) => {
            &[Control, C]
        }
        (
            Act::Paste,
            Kind::Files
            | Kind::TextOnly
            | Kind::OneFile
            | Kind::Remote
            | Kind::Stream
            | Kind::Other,
        ) => &[Control, V],
    }
}

/// Such as Ctrl+V: what pastes in most programs here, if the window is not known.
pub fn usual_paste() -> String {
    joined(Act::Paste, Kind::Other)
}

fn joined(act: Act, kind: Kind) -> String {
    let names: Vec<_> = keys(act, kind).iter().map(|key| key.name()).collect();
    names.join("+")
}

/// Why no key was pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unpressed {
    /// The Human wants to paste by hand.
    Off,
    /// This desktop lets no program press keys.
    Impossible,
    /// macOS asks the Human first.
    NotAllowed,
    /// The window belongs to a program with more rights than murmur.
    Elevated,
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
            Self::Off => "press.off",
            Self::Impossible => "press.impossible",
            Self::NotAllowed => "press.not_allowed",
            Self::Elevated => "press.elevated",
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
            Self::Off => "\"Paste where the cursor is\" is off.",
            Self::Impossible => "This desktop does not let murmur press keys.",
            Self::NotAllowed => {
                "macOS does not let murmur press keys. Allow it in System Settings, Privacy & \
                 Security, Accessibility."
            }
            Self::Elevated => {
                "The window in front runs as administrator, so murmur cannot press keys."
            }
            Self::NoFocus => "No window was in front.",
            Self::Moved => "Another window is in front now.",
            Self::Held => "You held the keys for too long.",
            Self::Failed(_) => "murmur could not press the keys.",
        })
    }
}

impl Focus {
    /// The keys that do this in this window, such as "Ctrl+V".
    pub fn keys(&self, act: Act) -> String {
        joined(act, self.kind)
    }

    /// Its window, for the clipboard, which tells when its program reads.
    pub fn window(&self) -> u64 {
        self.id
    }

    /// For tests in other crates. No window has this number.
    pub fn for_tests(program: &str, kind: Kind) -> Self {
        Self {
            id: u64::MAX,
            program: program.into(),
            kind,
        }
    }

    /// Whether the keys for copy do nothing else there. On Linux, text that is marked can be
    /// read without a key, and an unknown window can be a terminal.
    pub fn can_press_copy(&self) -> bool {
        match self.kind {
            Kind::Files => true,
            // They would go to the other computer.
            Kind::Stream => false,
            _ => cfg!(any(target_os = "macos", windows)),
        }
    }

    /// Firefox on Linux does not tell what is marked in a field with one line. So if nothing
    /// else is marked, its key for copy has to show it.
    pub fn hides_marks(&self) -> bool {
        self.kind == Kind::OneFile
    }
}

/// `display` selects an X display; `None` uses the desktop's own one.
pub fn focus(display: Option<&str>) -> Result<Focus, Unpressed> {
    #[cfg(target_os = "linux")]
    return match display.is_some() || !is_on_wayland() {
        true => x11::focus(display),
        false => wayland::focus(),
    };
    #[cfg(not(target_os = "linux"))]
    {
        let _ = display;
        #[cfg(target_os = "macos")]
        return mac::focus();
        #[cfg(windows)]
        return windows::focus();
    }
}

/// The words on top of the window.
#[cfg(any(target_os = "linux", windows))]
pub(crate) fn title(focus: &Focus) -> Option<String> {
    #[cfg(target_os = "linux")]
    return (!is_on_wayland()).then(|| x11::title(focus)).flatten();
    #[cfg(windows)]
    windows::title(focus)
}

/// The process that opened it.
#[cfg(target_os = "linux")]
pub(crate) fn process(focus: &Focus) -> Option<u32> {
    (!is_on_wayland()).then(|| x11::process(focus)).flatten()
}

/// Why murmur can press no keys on this desktop, if that is so for every window.
pub fn problem() -> Option<Unpressed> {
    #[cfg(target_os = "linux")]
    return is_on_wayland().then(wayland::problem).flatten();
    #[cfg(target_os = "macos")]
    return (!mac::is_allowed()).then_some(Unpressed::NotAllowed);
    #[cfg(windows)]
    return None;
}

/// Waits until no key is held, then presses the keys if `focus` still has the focus.
pub fn press(display: Option<&str>, focus: &Focus, act: Act) -> Result<(), Unpressed> {
    #[cfg(target_os = "linux")]
    return match display.is_some() || !is_on_wayland() {
        true => x11::press(display, focus, act),
        false => wayland::press(focus, act),
    };
    #[cfg(not(target_os = "linux"))]
    {
        let _ = display;
        #[cfg(target_os = "macos")]
        return mac::press(focus, act);
        #[cfg(windows)]
        return windows::press(focus, act);
    }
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
    fn a_terminal_never_gets_the_keys_that_stop_programs() {
        for kind in [Kind::Terminal, Kind::OldTerminal] {
            assert_ne!(keys(Act::Copy, kind), [Key::Control, Key::C]);
        }
        let focus = |kind| Focus {
            id: 1,
            program: "x".into(),
            kind,
        };
        if cfg!(target_os = "macos") {
            assert_eq!(focus(Kind::Terminal).keys(Act::Paste), "Cmd+V");
        } else {
            assert_eq!(focus(Kind::Terminal).keys(Act::Paste), "Ctrl+Shift+V");
            assert_eq!(focus(Kind::OldTerminal).keys(Act::Paste), "Shift+Insert");
            assert_eq!(focus(Kind::Other).keys(Act::Copy), "Ctrl+C");
            assert_eq!(focus(Kind::OneFile).keys(Act::Copy), "Ctrl+Insert");
        }
    }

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
