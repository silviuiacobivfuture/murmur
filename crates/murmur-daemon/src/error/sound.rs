//! Why there is no sound.

use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundError {
    /// Nothing there plays one, or it did not answer in time.
    Nothing,
    VolumeZero,
}

impl fmt::Display for SoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nothing => "this machine did not play the sound",
            Self::VolumeZero => "the sounds of murmur have no volume on this machine",
        })
    }
}

impl std::error::Error for SoundError {}

impl Diagnostic for SoundError {
    fn code(&self) -> &'static str {
        match self {
            Self::Nothing => "sound.none",
            Self::VolumeZero => "sound.volume",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Nothing => "its player or the page did not answer in time",
            Self::VolumeZero => "the volume is 0, so another machine plays them",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Nothing => "run `murmur doctor` on that machine",
            Self::VolumeZero => "run `murmur sounds volume 60`",
        }
        .into()
    }
}
