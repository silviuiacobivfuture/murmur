//! What to know about the keys if Moonlight or Sunshine is used here.

use murmur_desktop::stream::{self, Capture};

use crate::settings::Settings;

/// The name of the setting in Moonlight.
const SETTING: &str = "\"Capture system keyboard shortcuts\"";
/// What switches it on that murmur passes its keys on.
const ON: &str = "murmur config set stream-keys on";

/// What decides where a key goes that is pressed while Moonlight is in front.
struct Way {
    capture: Capture,
    /// murmur asks the other machine to do it.
    passes: bool,
    /// The Human chose a key that Moonlight keeps for itself.
    kept: Option<String>,
    paste: String,
}

impl Way {
    fn now() -> Option<Self> {
        let capture = stream::moonlight()?;
        let settings = Settings::load();
        let kept = settings.hotkeys.taken_by_moonlight();
        Some(Self {
            capture,
            passes: settings.screen.streams,
            kept: kept.map(ToString::to_string),
            paste: settings.hotkeys.history.to_string(),
        })
    }

    fn arrives(&self) -> bool {
        self.kept.is_none() && (self.passes || self.capture != Capture::Off)
    }

    fn about(&self) -> String {
        if let Some(kept) = &self.kept {
            return format!(
                "In a Moonlight stream, Moonlight takes {kept} itself. For other keys, run \
                 `murmur hotkeys install --help`."
            );
        }
        if self.passes {
            return "In a Moonlight stream, the keys of murmur work on the computer that you \
                    see, if it is a machine of yours."
                .into();
        }
        match self.capture {
            Capture::Off => format!(
                "In a Moonlight stream, the keys of murmur stay on this computer. To change \
                 that, run `{ON}`."
            ),
            Capture::FullScreen => "In a Moonlight stream, the keys of murmur reach the other \
                                    computer only while Moonlight itself fills the screen."
                .into(),
            Capture::Always => {
                "In a Moonlight stream, Moonlight sends the keys of murmur to the other computer."
                    .into()
            }
        }
    }

    /// For a notice, which has less room.
    fn short(&self) -> String {
        match self.arrives() {
            true => format!("In a Moonlight stream, paste with {}.", self.paste),
            false => self.about(),
        }
    }
}

/// For the screens, in full. `None` if this computer has nothing to do with a stream.
pub(crate) fn about() -> Option<String> {
    let here = stream::is_streamed().then(|| match Settings::load().screen.streams {
        true => "This computer is streamed now. The keys of murmur work in the stream as well.",
        false => "This computer is streamed now, but murmur takes no keys from the stream.",
    });
    let all = here.map(str::to_owned).into_iter();
    let all: Vec<_> = all.chain(Way::now().map(|way| way.about())).collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// Whether no key of murmur can work in a stream.
pub(super) fn keeps_keys() -> Option<bool> {
    Way::now().map(|way| !way.arrives())
}

/// For the notice after a copy, and only once for each text.
pub(crate) fn news() -> Option<String> {
    let text = Way::now()?.short();
    let told = std::fs::read_to_string(note()).unwrap_or_default();
    (told != text).then_some(text)
}

/// The Human saw it.
pub(crate) fn was_told() {
    if let Some(way) = Way::now() {
        // At worst it is said once more.
        let _ = std::fs::write(note(), way.short());
    }
}

fn note() -> std::path::PathBuf {
    murmur_cli::data_folder().join("moonlight-told")
}

/// What to do in Moonlight if murmur cannot pass the keys on.
pub(crate) fn instead() -> String {
    match stream::moonlight() {
        Some(Capture::Always) => "press the keys for copy and paste of the program there".into(),
        _ => format!("set {SETTING} to \"always\" in Moonlight, then press the key again"),
    }
}

/// How to paste what another machine copied just now, if the Human sees this one in a stream.
pub(crate) fn offer() -> Option<String> {
    let paste = || Settings::load().hotkeys.history.to_string();
    stream::is_streamed().then(|| format!("Paste it on this computer with {}.", paste()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_to_change_is_said_only_if_it_has_to_be_changed() {
        let way = |capture, passes, kept: Option<&str>| Way {
            capture,
            passes,
            kept: kept.map(str::to_owned),
            paste: "Ctrl+Alt+Super+V".into(),
        };
        let works = "In a Moonlight stream, paste with Ctrl+Alt+Super+V.";
        for (capture, passes) in [
            (Capture::Off, true),
            (Capture::FullScreen, false),
            (Capture::Always, false),
        ] {
            assert_eq!(way(capture, passes, None).short(), works);
        }
        let off = way(Capture::Off, false, None);
        assert!(!off.arrives() && off.short().contains(ON));
        let kept = way(Capture::Always, true, Some("Ctrl+Alt+Shift+V"));
        assert!(!kept.arrives() && kept.short().contains("takes Ctrl+Alt+Shift+V"));
    }
}
