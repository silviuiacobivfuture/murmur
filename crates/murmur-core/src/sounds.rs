//! The sounds of murmur. They are worked out from a few notes, so there are no files
//! with a licence of their own.

use std::{f64::consts::TAU, fmt};

use serde::{Deserialize, Serialize};

const RATE: u32 = 22_050;
/// The end of a note goes on for this long, so that it does not click.
const RELEASE: f64 = 0.012;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    /// Two notes that rise, as a question does.
    Call,
    /// One short note.
    Message,
    /// Three quick notes that rise.
    Done,
    /// Two low notes that fall.
    Problem,
    /// Hardly more than a tap.
    Soft,
}

struct Note {
    /// In seconds.
    at: f64,
    lasts: f64,
    hertz: f64,
    loud: f64,
}

const fn note(at: f64, lasts: f64, hertz: f64, loud: f64) -> Note {
    Note {
        at,
        lasts,
        hertz,
        loud,
    }
}

impl Sound {
    pub const ALL: [Self; 5] = [
        Self::Call,
        Self::Message,
        Self::Done,
        Self::Problem,
        Self::Soft,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Call => "call",
            Self::Message => "message",
            Self::Done => "done",
            Self::Problem => "problem",
            Self::Soft => "soft",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sound| sound.as_str() == name)
    }

    fn notes(self) -> &'static [Note] {
        const CALL: &[Note] = &[note(0.0, 0.30, 659.3, 0.8), note(0.15, 0.45, 987.8, 0.9)];
        const MESSAGE: &[Note] = &[note(0.0, 0.32, 880.0, 0.7)];
        const DONE: &[Note] = &[
            note(0.0, 0.22, 523.3, 0.7),
            note(0.09, 0.22, 659.3, 0.7),
            note(0.18, 0.42, 784.0, 0.8),
        ];
        const PROBLEM: &[Note] = &[note(0.0, 0.28, 392.0, 0.9), note(0.18, 0.45, 311.1, 1.0)];
        const SOFT: &[Note] = &[note(0.0, 0.14, 587.3, 0.45)];
        match self {
            Self::Call => CALL,
            Self::Message => MESSAGE,
            Self::Done => DONE,
            Self::Problem => PROBLEM,
            Self::Soft => SOFT,
        }
    }

    /// As a WAV file, at 0 to 100 percent.
    pub fn wav(self, volume: u8) -> Vec<u8> {
        let notes = self.notes();
        let ends = notes.iter().map(|note| note.at + note.lasts);
        let seconds = ends.fold(0.0, f64::max) + RELEASE;
        let count = (seconds * f64::from(RATE)).ceil() as u32;
        // The ear hears twice as loud where the wave is much more than twice as high.
        let height = (f64::from(volume.min(100)) / 100.0).powi(2) * 0.7;
        let samples = (0..count).map(|index| {
            let time = f64::from(index) / f64::from(RATE);
            let sum: f64 = notes.iter().map(|note| note.wave(time)).sum();
            ((sum * height).clamp(-1.0, 1.0) * f64::from(i16::MAX)) as i16
        });
        let bytes = count * 2;
        let mut wav = Vec::with_capacity(44 + bytes as usize);
        wav.extend(b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        // Plain samples, on one channel.
        wav.extend([1_u16, 1].map(u16::to_le_bytes).concat());
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 2).to_le_bytes());
        wav.extend([2_u16, 16].map(u16::to_le_bytes).concat());
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        wav.extend(samples.flat_map(i16::to_le_bytes));
        wav
    }
}

impl Note {
    fn wave(&self, time: f64) -> f64 {
        let time = time - self.at;
        if !(0.0..self.lasts + RELEASE).contains(&time) {
            return 0.0;
        }
        let begins = (time / 0.006).min(1.0);
        let fades = (-5.0 * time / self.lasts).exp();
        let ends = ((self.lasts + RELEASE - time) / RELEASE).min(1.0);
        let turn = TAU * self.hertz * time;
        // The higher parts fade sooner, as on a bell.
        let tone =
            turn.sin() + 0.25 * fades * (2.0 * turn).sin() + 0.1 * fades * (3.0 * turn).sin();
        tone / 1.35 * begins * fades * ends * self.loud
    }
}

impl fmt::Display for Sound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(wav: &[u8]) -> Vec<i16> {
        let pairs = wav[44..].chunks_exact(2);
        pairs
            .map(|two| i16::from_le_bytes([two[0], two[1]]))
            .collect()
    }

    #[test]
    fn each_sound_is_short_and_begins_and_ends_in_silence() {
        for sound in Sound::ALL {
            let wav = sound.wav(100);
            assert_eq!(&wav[..4], b"RIFF");
            let said = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]);
            assert_eq!(said as usize, wav.len() - 44, "{sound}");
            let samples = samples(&wav);
            assert!(samples.len() < RATE as usize * 7 / 10, "{sound} is long");
            let loudest = samples.iter().map(|one| one.unsigned_abs()).max().unwrap();
            assert!((2_000..32_767).contains(&loudest), "{sound}: {loudest}");
            for edge in [samples[0], samples[samples.len() - 1]] {
                assert!(edge.unsigned_abs() < 200, "{sound} clicks: {edge}");
            }
        }
    }

    #[test]
    fn the_volume_makes_it_quieter_down_to_nothing() {
        let loudest = |volume| {
            let all = samples(&Sound::Call.wav(volume));
            all.into_iter().map(i16::unsigned_abs).max().unwrap()
        };
        assert!(loudest(100) > loudest(60) && loudest(60) > loudest(20));
        assert_eq!(loudest(0), 0);
        assert_eq!(loudest(255), loudest(100));
    }

    #[test]
    fn no_two_sounds_are_the_same() {
        for (index, sound) in Sound::ALL.into_iter().enumerate() {
            assert_eq!(Sound::from_name(sound.as_str()), Some(sound));
            for other in &Sound::ALL[index + 1..] {
                assert_ne!(sound.wav(50), other.wav(50));
            }
        }
    }
}
