//! Sounds for what the Human should know.

use clap::{Subcommand, ValueEnum};
use murmur_proto::QuietHours;

use super::Switch;

pub const SOUNDS: &str = "\
Exactly one machine plays: the one that you used last. If you used none in the last
5 minutes, it is your main machine.

Examples:
  murmur sounds                      See if they are on, and which machine plays now
  murmur sounds pause 1h             No sound for an hour, on any machine
  murmur sounds pause tomorrow       No sound until 8:00 tomorrow
  murmur sounds quiet 22:00-07:00    No sound at night
  murmur sounds set done done        Hear also when an agent is done
  murmur sounds volume 30            On this machine only
  murmur sounds test --on laptop     Play one on another machine";

#[derive(Debug, Clone, Subcommand)]
pub enum Sounds {
    /// Turn sounds on, on all your machines
    On,
    /// Turn sounds off, on all your machines
    Off,
    /// Play one now on this machine, or on the one of --on
    Test {
        #[arg(value_enum)]
        sound: Option<SoundWord>,
    },
    /// Make no sound for some time, such as 1h, 30m or tomorrow. `off` ends the pause
    Pause {
        #[arg(value_name = "TIME", default_value = "1h", value_parser = pause)]
        time: Pause,
    },
    /// Make no sound at these hours, such as 22:00-07:00. `off` for none
    Quiet {
        #[arg(value_name = "HOURS", value_parser = quiet)]
        hours: Quiet,
    },
    /// Make no sound while murmur is in front of you
    InFront {
        /// `off`: no sound while you look at murmur. `on`: sounds there too
        #[arg(value_enum)]
        sounds: Switch,
    },
    /// Set how loud this machine plays, from 0 to 100. With 0, another machine plays
    Volume {
        #[arg(value_parser = clap::value_parser!(u8).range(0..=100))]
        volume: u8,
    },
    /// Choose the machine that plays: auto, or the name of one
    Machine {
        /// auto is the machine that you used last
        #[arg(value_name = "auto|NAME")]
        machine: String,
    },
    /// Choose the sound for one kind of news, or turn it off
    Set {
        #[arg(value_enum)]
        kind: KindWord,
        #[arg(value_enum)]
        sound: SoundWord,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pause {
    Minutes(u64),
    Tomorrow,
    Off,
}

fn pause(text: &str) -> Result<Pause, String> {
    let wrong = || "write a time such as 1h or 30m, or tomorrow, or off".to_owned();
    match text {
        "tomorrow" => return Ok(Pause::Tomorrow),
        "off" => return Ok(Pause::Off),
        _ => {}
    }
    let (number, unit) = match (text.strip_suffix('h'), text.strip_suffix('m')) {
        (Some(number), _) => (number, 60),
        (_, Some(number)) => (number, 1),
        _ => return Err(wrong()),
    };
    let number: u16 = number.trim().parse().map_err(|_| wrong())?;
    let minutes = u64::from(number) * unit;
    match minutes {
        0 => Err(wrong()),
        // A forgotten pause would hide what the Human wants to know.
        10_081.. => Err("a pause is at most 7 days, which is 168h".into()),
        minutes => Ok(Pause::Minutes(minutes)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quiet(pub Option<QuietHours>);

fn quiet(text: &str) -> Result<Quiet, String> {
    if text == "off" {
        return Ok(Quiet(None));
    }
    let hours = QuietHours::parse(text);
    let hours = hours.ok_or("write two times, such as 22:00-07:00, or off")?;
    Ok(Quiet(Some(hours)))
}

/// The names of `SoundKind`, with what they are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum KindWord {
    /// An agent needs you
    Needs,
    /// Another person needs you
    People,
    /// Something went wrong
    Trouble,
    /// An agent answered you
    Answers,
    /// A machine is away or needs care
    Machines,
    /// Work is done
    Done,
    /// A file arrived, or there is a new version
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SoundWord {
    /// Two rising notes, which call you
    Call,
    /// One short note
    Message,
    /// Three notes that come to an end
    Done,
    /// Two low notes
    Problem,
    /// One quiet note
    Soft,
    /// No sound
    Off,
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum;
    use murmur_core::Sound;
    use murmur_proto::SoundKind;

    use super::*;

    #[test]
    fn the_words_are_the_names_that_the_rest_of_murmur_uses() {
        let word =
            |value: Option<clap::builder::PossibleValue>| value.unwrap().get_name().to_owned();
        let kinds = KindWord::value_variants().iter();
        let kinds: Vec<_> = kinds.map(|kind| word(kind.to_possible_value())).collect();
        assert_eq!(kinds, SoundKind::ALL.map(SoundKind::as_str));
        let sounds = SoundWord::value_variants().iter();
        let sounds: Vec<_> = sounds.map(|it| word(it.to_possible_value())).collect();
        let known = Sound::ALL.map(Sound::as_str);
        assert_eq!(sounds, [known.as_slice(), &["off"]].concat());
    }

    #[test]
    fn a_pause_is_a_time_and_nothing_else() {
        assert_eq!(pause("1h"), Ok(Pause::Minutes(60)));
        assert_eq!(pause("45m"), Ok(Pause::Minutes(45)));
        assert_eq!(pause("tomorrow"), Ok(Pause::Tomorrow));
        assert_eq!(pause("off"), Ok(Pause::Off));
        for wrong in ["", "h", "0m", "1", "-1h", "169h", "1d", "1ä"] {
            assert!(pause(wrong).is_err(), "{wrong}");
        }
    }
}
