//! Sounds for what the Human should know.

use clap::{
    Subcommand, ValueEnum,
    builder::{PossibleValue, PossibleValuesParser, TypedValueParser},
};
use murmur_proto::{NewsKind, QuietHours, SoundKind};

use super::Switch;

pub const SOUNDS: &str = "\
Exactly one machine plays: the one that you used last, however long ago. One that is off or
has no loudspeaker is left out.

Examples:
  murmur sounds                      See if they are on, and which machine plays now
  murmur sounds pause 1h             No sound for an hour, on any machine
  murmur sounds pause tomorrow       No sound until 8:00 tomorrow
  murmur sounds quiet 22:00-07:00    No sound at night
  murmur sounds set done done        Hear also when an agent is done
  murmur sounds set too_hot off      No sound for this one type
  murmur sounds volume 30            On this machine only
  murmur sounds test --on laptop     Play one on another machine";

pub const NOTIFICATIONS: &str = "\
The switches count on all your machines. A type without a pop-up stays in murmur.
To turn off all pop-ups of one machine: murmur config set notifications off

The look, the places and the progress card are settings of one machine. Add --on MACHINE
to change them on another one.

Examples:
  murmur notifications                  See every type, with its pop-up and sound
  murmur notifications too_hot off      No pop-up if a machine is too hot
  murmur notifications machines off     None for this whole group
  murmur sounds set too_hot off         No sound for it
  murmur notifications style murmur     Use murmur's own boxes, not those of the desktop
  murmur notifications place boxes top  Show them at the top of the screen
  murmur notifications place progress bottom-left --edge 40
  murmur notifications progress off     Show no card while files are on their way
  murmur notifications test             See both places for a few seconds";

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
    /// Choose the sound for one type of news or a whole group, or turn it off
    Set {
        #[arg(value_name = "TYPE", value_parser = whats())]
        what: What,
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

/// One type of notification, or a whole group of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Group(SoundKind),
    Type(NewsKind),
}

/// Reads the names of `SoundKind` and `NewsKind`, and lists them in the help.
pub fn whats() -> impl TypedValueParser<Value = What> {
    let groups = SoundKind::ALL.map(|kind| {
        let about = format!("All of: {}", kind.title());
        PossibleValue::new(kind.as_str()).help(about)
    });
    let types = NewsKind::ALL.map(|news| PossibleValue::new(news.as_str()).help(news.title()));
    let names = groups.into_iter().chain(types);
    PossibleValuesParser::new(names).try_map(|name| {
        let group = SoundKind::from_name(&name).map(What::Group);
        let found = group.or_else(|| NewsKind::from_name(&name).map(What::Type));
        found.ok_or("there is no such type")
    })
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

    use super::*;

    #[test]
    fn the_words_are_the_names_that_the_rest_of_murmur_uses() {
        let word =
            |value: Option<clap::builder::PossibleValue>| value.unwrap().get_name().to_owned();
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
