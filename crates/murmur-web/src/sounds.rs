//! Playing sounds on the page and their settings, compiled into the binary. The page loads
//! them once it is there, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use hyper::body::Bytes;
use murmur_core::Sound;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
const SCRIPT: &str = concat!(
    include_str!("../page/sounds/presence.js"),
    include_str!("../page/sounds/player.js"),
    include_str!("../page/sounds/news.js"),
    include_str!("../page/sounds/settings.js"),
    include_str!("../page/sounds/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

/// As loud as they get. The page has a volume of its own.
static ALL: LazyLock<[(Sound, Bytes); 5]> =
    LazyLock::new(|| Sound::ALL.map(|sound| (sound, sound.wav(100).into())));

/// By a path such as `/sounds/call.wav`.
pub(crate) fn wav(path: &str) -> Option<Bytes> {
    let name = path.strip_prefix("/sounds/")?.strip_suffix(".wav")?;
    let sound = Sound::from_name(name)?;
    let found = ALL.iter().find(|(one, _)| *one == sound)?;
    Some(found.1.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 20_000, "{} bytes", SERVED.len());
        let sounds: usize = ALL.iter().map(|(_, wav)| wav.len()).sum();
        assert!(sounds < 150_000, "{sounds} bytes");
    }

    #[test]
    fn every_sound_has_a_path_and_nothing_else_has() {
        for sound in Sound::ALL {
            let wav = wav(&format!("/sounds/{sound}.wav"));
            assert!(wav.is_some_and(|wav| wav.starts_with(b"RIFF")));
        }
        assert_eq!(wav("/sounds/bell.wav"), None);
        assert_eq!(wav("/sounds/../page.js"), None);
    }
}
