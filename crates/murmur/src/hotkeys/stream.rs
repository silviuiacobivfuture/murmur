//! What to know about the keys if Moonlight or Sunshine is used here.

use murmur_desktop::{
    press::{self, Kind},
    stream::{self, Capture},
};
use murmur_proto::Failure;
use tokio::task::block_in_place;

const PASTE: &str = "Super+Alt+Shift+V";
/// The name of the setting in Moonlight.
const SETTING: &str = "\"Capture system keyboard shortcuts\"";

/// For the screens, in full. `None` if this computer has nothing to do with a stream.
pub(crate) fn about() -> Option<String> {
    let there = stream::moonlight().map(near);
    let here = stream::is_streamed().then(|| {
        "This computer is streamed now. In the stream, use the keys with Super+Alt+Shift."
            .to_owned()
    });
    let all: Vec<_> = here.into_iter().chain(there).collect();
    (!all.is_empty()).then(|| all.join(" "))
}

fn near(capture: Capture) -> String {
    let reach = match capture {
        Capture::Off => format!(
            "But now they stay on this computer. To change that, set {SETTING} to on in Moonlight."
        ),
        Capture::FullScreen => {
            "They reach the other computer only while the stream fills the screen.".into()
        }
        Capture::Always => "Moonlight sends them to the other computer.".into(),
    };
    format!(
        "In a Moonlight stream, use the keys with Super+Alt+Shift. Moonlight takes those with \
         Ctrl+Alt+Shift, and its V types the clipboard of this computer as text. {reach}"
    )
}

/// Whether Moonlight is set so that no key of murmur can work in a stream.
pub(super) fn keeps_keys() -> Option<bool> {
    stream::moonlight().map(|capture| capture == Capture::Off)
}

/// For the notice after a copy, and only once for each state of Moonlight.
pub(crate) fn news() -> Option<String> {
    let capture = stream::moonlight()?;
    let told = std::fs::read_to_string(note()).unwrap_or_default();
    (told != state(capture)).then(|| short(capture))
}

fn short(capture: Capture) -> String {
    let mut text = format!("In a Moonlight stream, paste with {PASTE}.");
    if capture == Capture::Off {
        text += &format!(" First set {SETTING} to on in Moonlight.");
    }
    text
}

/// The Human saw it.
pub(crate) fn was_told() {
    if let Some(capture) = stream::moonlight() {
        // At worst it is said once more.
        let _ = std::fs::write(note(), state(capture));
    }
}

fn state(capture: Capture) -> String {
    format!("{capture:?}")
}

fn note() -> std::path::PathBuf {
    murmur_cli::data_folder().join("moonlight-told")
}

/// A key that arrives here while the Human looks at another computer was meant for that one.
pub(crate) fn check_front() -> Result<(), Failure> {
    match block_in_place(|| press::focus(None)) {
        Ok(focus) if focus.kind == Kind::Stream => Err(stayed()),
        _ => Ok(()),
    }
}

fn stayed() -> Failure {
    Failure {
        code: "press.stream".into(),
        message: "the key did not reach the other computer".into(),
        why: "Moonlight is in front, and it left the key to this computer".into(),
        fix: format!("set {SETTING} to on in Moonlight, then press the key in the stream again"),
    }
}

/// How to paste what another machine copied just now, if the Human sees this one in a stream.
pub(crate) fn offer() -> Option<String> {
    stream::is_streamed().then(|| format!("Paste it on this computer with {PASTE}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_to_change_is_said_only_if_it_has_to_be_changed() {
        assert!(near(Capture::Off).contains(SETTING) && short(Capture::Off).contains(SETTING));
        for capture in [Capture::FullScreen, Capture::Always] {
            assert!(!near(capture).contains(SETTING));
            assert_eq!(
                short(capture),
                "In a Moonlight stream, paste with Super+Alt+Shift+V."
            );
        }
    }
}
