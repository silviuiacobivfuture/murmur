//! Access to a room for another person.

use clap::{Args, ValueEnum};
use murmur_proto::{Danger, SHARE_MILLIS, ShareLevel};

use super::Yes;

pub const SHARE: &str = "\
Examples:
  murmur room share ann                       They only look, for 8 hours
  murmur room share ann --level answer        They also answer what waits for you
  murmur room share ann --level full --for 2h --machines desk
  murmur room share ann --for until-ended

Levels: view, answer, full. Full access lets them write to your agents, and so make
your computer do things. It needs your murmur password each time. Invite a person
first, with `murmur invite <name>`. To end it: murmur room unshare <name>";

#[derive(Debug, Args)]
pub struct Share {
    /// Who gets access; they must be in this room
    pub person: String,
    /// What they can do with your agents
    #[arg(long, value_enum, default_value_t = ShareWord::View)]
    pub level: ShareWord,
    /// Your machines that it counts for [default: all of yours in this room]
    #[arg(long, value_name = "MACHINE", value_delimiter = ',')]
    pub machines: Vec<String>,
    /// How long, such as 30m, 8h or 7d, or `until-ended`
    #[arg(long = "for", value_name = "TIME", value_parser = time, default_value = "8h")]
    pub time: ShareTime,
    /// With full access: what they may do without asking you
    #[arg(long, value_enum, value_name = "WHAT", value_delimiter = ',')]
    pub trust: Vec<TrustWord>,
    #[command(flatten)]
    pub yes: Yes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShareWord {
    /// See messages, notifications and questions
    View,
    /// Also allow, deny and answer what waits for you
    Answer,
    /// Also write to your agents, start and stop them
    Full,
}

impl ShareWord {
    pub fn level(self) -> ShareLevel {
        match self {
            Self::View => ShareLevel::View,
            Self::Answer => ShareLevel::Answer,
            Self::Full => ShareLevel::Full,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TrustWord {
    /// Start an agent again the way it ran before
    Start,
    /// Let messages reach an agent with fewer questions
    Policy,
    /// Remove an agent from the room
    Remove,
}

impl TrustWord {
    pub fn danger(self) -> Danger {
        match self {
            Self::Start => Danger::StartUnasked,
            Self::Policy => Danger::LooserPolicy,
            Self::Remove => Danger::RemoveAgent,
        }
    }
}

/// `None` until it is ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareTime(pub Option<u64>);

pub(super) fn time(text: &str) -> Result<ShareTime, String> {
    const MINUTE: u64 = 60_000;
    let wrong = || "write a time such as 30m, 8h or 7d, or until-ended".to_owned();
    if text == "until-ended" {
        return Ok(ShareTime(None));
    }
    let (number, unit) = [('m', MINUTE), ('h', 60 * MINUTE), ('d', 1440 * MINUTE)]
        .into_iter()
        .find_map(|(end, unit)| Some((text.strip_suffix(end)?, unit)))
        .ok_or_else(wrong)?;
    let number: u16 = number.trim().parse().map_err(|_| wrong())?;
    match u64::from(number) * unit {
        0 => Err(wrong()),
        // Longer than that is a decision of its own, in words.
        millis if millis > 90 * 1440 * MINUTE => {
            Err("at most 90d; for longer, write until-ended".into())
        }
        millis => Ok(ShareTime(Some(millis))),
    }
}

/// What the help says is what counts.
const _: () = assert!(SHARE_MILLIS == 8 * 3_600_000);
