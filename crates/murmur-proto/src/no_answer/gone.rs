//! The words for a machine that is gone.

use murmur_core::Label;

use super::Words;
use crate::Gone;

fn all(names: &[Label]) -> String {
    match names {
        [] => "another machine".into(),
        [one] => one.to_string(),
        [first @ .., last] => {
            let first: Vec<_> = first.iter().map(ToString::to_string).collect();
            format!("{} and {last}", first.join(", "))
        }
    }
}

impl Gone {
    /// Whether it said itself that it goes.
    pub fn is_goodbye(&self) -> bool {
        matches!(self, Self::SwitchedOff | Self::Stopped)
    }

    /// Whether the log calls it a warning. A laptop goes away all the time.
    pub fn is_fault(&self) -> bool {
        !self.is_goodbye() && !matches!(self, Self::Unknown | Self::Theirs | Self::BatteryEmpty)
    }

    pub fn words(&self, machine: &Label) -> Words {
        let silent = || format!("{machine} does not answer");
        let look = || format!("Look at {machine}. If it hangs, start it again.");
        match self {
            Self::SwitchedOff => Words::new(
                format!("{machine} was switched off"),
                "It said so before it went. Messages wait until it is back.",
                format!("Switch {machine} on."),
            ),
            Self::Stopped => Words::new(
                format!("murmur was stopped on {machine}"),
                "It said so before it went. After an update it comes back by itself.",
                format!("If it does not come back, type `murmur service start` on {machine}."),
            ),
            Self::HereOffline => Words::new(
                "This machine reaches none of your machines",
                format!("Probably the net of this machine is the cause, and not {machine}."),
                "Look at the network and at Tailscale on this machine.",
            ),
            Self::OnlyHere { others } => Words::new(
                format!("Only this machine does not reach {machine}"),
                format!(
                    "It still answers {}. Probably something blocks the way between the two.",
                    all(others)
                ),
                "Look at Tailscale and at the firewall on both machines.",
            ),
            Self::NoMurmur => Words::new(
                format!("murmur does not answer on {machine}"),
                "Tailscale still sees the computer. Probably murmur stopped or hangs there.",
                format!("Type `murmur fix` on {machine}."),
            ),
            Self::Crashes { times } => Words::new(
                format!("murmur fails again and again on {machine}"),
                format!("It started {times} times in an hour, and never said that it stops."),
                format!("Read `murmur logs --machines {machine} --level error`."),
            ),
            Self::MemoryFull => Words::new(
                silent(),
                "Probably its memory was full: it was so shortly before.",
                look(),
            ),
            Self::DiskFull => Words::new(
                silent(),
                "Probably its disk was full: it was so shortly before.",
                format!("Make space on {machine}, then start it again."),
            ),
            Self::TooHot => Words::new(
                silent(),
                "Probably it was too hot: it was so shortly before.",
                format!("Let {machine} cool down and look at its fans, then start it again."),
            ),
            Self::BatteryEmpty => Words::new(
                silent(),
                "Probably its battery is empty: it was almost so shortly before.",
                format!("Connect {machine} to power."),
            ),
            Self::Together { others } => Words::new(
                silent(),
                format!(
                    "It went at the same moment as {}. Probably their network or power is down.",
                    all(others)
                ),
                "Look at the network where these machines are.",
            ),
            Self::Unknown => Words::new(
                silent(),
                "It said nothing before. Probably it sleeps, or has no power or no network.",
                format!("Look if {machine} is on and has a network."),
            ),
            Self::Theirs => Words::new(
                silent(),
                "It belongs to somebody else, and only they can see why.",
                "Ask them.",
            ),
        }
    }
}
