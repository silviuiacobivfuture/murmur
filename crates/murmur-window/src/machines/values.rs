//! Each value of a machine: how it is called, what it is now, and how the graph draws
//! it. The page has the same words in `machine/values.js`.

use murmur_proto::{
    Charging, Heat, Known, Live, Missing, Point, Pressure, Specs, Speed, Warning, WarningKind,
};

use super::{Gauges, words::*};
use crate::{text, theme::Tone};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Metric {
    #[default]
    Cpu,
    Memory,
    Swap,
    Heat,
    Full,
    Battery,
    Net,
    Speed,
}

/// What a value is now.
#[derive(Default)]
pub struct Now {
    /// In tenths of a percent. `None` for what has no end.
    pub share: Option<u16>,
    /// Short, for the middle of a gauge.
    pub text: String,
    /// More of it, or why there is no value.
    pub about: String,
    pub is_missing: bool,
    pub tone: Option<Tone>,
}

impl Now {
    fn missing(why: impl Into<String>) -> Self {
        Self {
            about: why.into(),
            is_missing: true,
            ..Self::default()
        }
    }

    fn share(share: u16, about: String) -> Self {
        Self {
            share: Some(share),
            text: percent(share),
            about,
            ..Self::default()
        }
    }
}

fn has(warnings: &[Warning], kind: WarningKind) -> Option<Tone> {
    let is_there = warnings.iter().any(|warning| warning.kind == kind);
    is_there.then_some(Tone::Warn)
}

fn near(heat: &Heat) -> Option<Tone> {
    if heat.critical.is_some_and(|end| heat.now >= end) {
        Some(Tone::Bad)
    } else {
        let is_high = heat.high.is_some_and(|high| heat.now >= high);
        is_high.then_some(Tone::Warn)
    }
}

impl Metric {
    /// How many most machines have.
    pub const USUAL: usize = 7;

    const ALL: [Self; 8] = [
        Self::Cpu,
        Self::Memory,
        Self::Swap,
        Self::Heat,
        Self::Full,
        Self::Battery,
        Self::Net,
        Self::Speed,
    ];

    /// Those that this machine can have.
    pub fn of(live: &Live, specs: Option<&Specs>) -> Vec<Self> {
        let is_known = live.battery.value().is_some();
        let has_battery = specs.map_or(is_known, |specs| specs.has_battery);
        let all = Self::ALL.into_iter();
        all.filter(|one| *one != Self::Battery || has_battery)
            .collect()
    }

    pub fn name(self, live: Option<&Live>) -> &'static str {
        match self {
            Self::Cpu => "Processor",
            Self::Memory => "Memory",
            Self::Swap => live.map_or("Swap", |live| swap_name(live.swap.kind)),
            Self::Heat => "Temperature",
            Self::Full => "Disk space",
            Self::Battery => "Battery",
            Self::Net => "Network",
            Self::Speed => "Disk speed",
        }
    }

    pub fn now(self, live: &Live, known: &Gauges) -> Now {
        let specs = known.specs.as_ref();
        match self {
            Self::Cpu => {
                let threads = specs.map(|specs| u64::from(specs.threads));
                let threads = threads.map(|count| text::plural(count, "thread", "threads"));
                let clock = live.cpu.megahertz.value();
                let clock = clock.map(|clock| format!("{:.1} GHz", f64::from(*clock) / 1000.0));
                let about: Vec<_> = threads.into_iter().chain(clock).collect();
                Now::share(live.cpu.all, about.join(", "))
            }
            Self::Memory => {
                let memory = &live.memory;
                let tone = match memory.pressure.value() {
                    Some(Pressure::Critical) => Some(Tone::Bad),
                    Some(Pressure::Warning) => Some(Tone::Warn),
                    _ => has(&known.warnings, WarningKind::MemoryShort),
                };
                let share = per_mille(memory.used, memory.total);
                let now = Now::share(share, of(memory.used, memory.total));
                Now { tone, ..now }
            }
            Self::Swap => match swap_sum(&live.swap) {
                (_, 0) => {
                    let name = swap_name(live.swap.kind).to_lowercase();
                    Now::missing(format!("No {name} is set up"))
                }
                (used, total) => Now::share(per_mille(used, total), of(used, total)),
            },
            Self::Heat => match hottest(live) {
                Some(heat) => Now {
                    share: Some((heat_share(heat) * 1000.0).clamp(0.0, 1000.0) as u16),
                    text: degrees(heat.now),
                    about: text::one_line(&heat.name, 40),
                    tone: near(heat),
                    is_missing: false,
                },
                None => {
                    let why = match &live.heat {
                        Known::Missing(why) => *why,
                        Known::Is(_) => Missing::NotTold,
                    };
                    Now::missing(missing_words(why, "the temperature", specs))
                }
            },
            Self::Full => match fullest(live) {
                Some(disk) => {
                    let place = text::one_line(&disk.place, 40);
                    let about = format!("{} free on {place}", text::size(disk.available));
                    Now {
                        tone: has(&known.warnings, WarningKind::DiskFull),
                        ..Now::share(full_share(disk), about)
                    }
                }
                None => Now::missing("No disk was found"),
            },
            Self::Battery => match told(&live.battery, "the battery", specs) {
                Err(why) => Now::missing(why),
                Ok(battery) => {
                    let state = match battery.state {
                        Charging::Charging => "charging",
                        Charging::Discharging => "on battery",
                        Charging::Full => "full",
                        Charging::Idle => "plugged in, not charging",
                        Charging::Unknown => "",
                    };
                    let health = battery.health.value();
                    let health = health.map(|health| format!("health {}", percent(*health)));
                    let about = [Some(state.to_owned()), health].into_iter().flatten();
                    let about: Vec<_> = about.filter(|word| !word.is_empty()).collect();
                    let is_low = battery.state == Charging::Discharging && battery.charge < 150;
                    Now {
                        tone: is_low.then_some(Tone::Warn),
                        ..Now::share(battery.charge, about.join(", "))
                    }
                }
            },
            Self::Net => {
                let both = net_sum(live);
                rate(both, ["in", "out"])
            }
            Self::Speed => match told(&live.disk_speed, "the disk speed", specs) {
                Ok(both) => rate(both, ["read", "written"]),
                Err(why) => Now::missing(why),
            },
        }
    }

    /// The value in the history, and a second one beside it.
    pub fn at(self, point: &Point) -> Option<(f64, Option<f64>)> {
        let both = |speed: Speed| (speed.read as f64, Some(speed.written as f64));
        Some(match self {
            Self::Cpu => (point.cpu.into(), None),
            Self::Memory => (point.memory.into(), None),
            Self::Swap => (point.swap.into(), None),
            Self::Heat => (point.heat?.into(), None),
            Self::Full => (point.disk_full.into(), None),
            Self::Battery => return None,
            Self::Net => both(point.net),
            Self::Speed => both(point.disk?),
        })
    }

    /// What the two lines are called.
    pub fn lines(self) -> Option<[&'static str; 2]> {
        match self {
            Self::Net => Some(["Received", "Sent"]),
            Self::Speed => Some(["Read", "Written"]),
            _ => None,
        }
    }

    pub fn word(self, value: f64) -> String {
        match self {
            Self::Heat => degrees(value as i32),
            Self::Net | Self::Speed => speed(value as u64),
            _ => percent(value as u16),
        }
    }

    /// The end of the axis, above the most there is.
    pub fn top(self, live: Option<&Live>, most: f64) -> f64 {
        match self {
            Self::Net | Self::Speed => round_top(most),
            Self::Heat => {
                let heat = live.and_then(hottest);
                let end = heat.and_then(|heat| heat.critical.or(heat.high));
                f64::from(end.unwrap_or(0)).max(1000.0)
            }
            _ => 1000.0,
        }
    }

    /// From where on it needs a look, and that in words.
    pub fn limit(self, known: &Gauges) -> Option<(f64, String)> {
        match self {
            Self::Memory => {
                let left = known.limits.as_ref()?.memory;
                let at = 1000_u16.saturating_sub(left);
                (left > 0).then(|| (at.into(), format!("Warns at {}", percent(at))))
            }
            Self::Heat => {
                let high = hottest(known.live.as_ref()?)?.high?;
                Some((high.into(), format!("Hot from {}", degrees(high))))
            }
            _ => None,
        }
    }
}

fn of(used: u64, total: u64) -> String {
    format!("{} of {}", text::size(used), text::size(total))
}

fn rate(both: Speed, words: [&str; 2]) -> Now {
    let [first, second] = words;
    Now {
        text: speed(both.read + both.written),
        about: format!(
            "{} {first}, {} {second}",
            speed(both.read),
            speed(both.written)
        ),
        ..Now::default()
    }
}

/// A round number above the most there is, so that the axis is easy to read.
fn round_top(most: f64) -> f64 {
    let step = 10_f64.powf(most.max(1000.0).log10().floor());
    let tops = [1.0, 2.0, 5.0].map(|times| times * step);
    tops.into_iter()
        .find(|top| *top >= most)
        .unwrap_or(10.0 * step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axis_ends_at_a_round_number() {
        assert_eq!(round_top(0.0), 1000.0);
        assert_eq!(round_top(1_700_000.0), 2_000_000.0);
        assert_eq!(round_top(7_000_000.0), 10_000_000.0);
    }
}
