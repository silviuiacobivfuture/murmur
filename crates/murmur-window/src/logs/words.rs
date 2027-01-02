//! The words of the log, the same as in `log/words.js` of the page.

use murmur_proto::{LogLevel, LogPart, MachineLook, Signs, SignsPoint};

use super::list::Entry;
use crate::{icons, text, theme::Tone};

pub const NOT_KNOWN: &str = "Not known";
const HOUR: u64 = 60 * 60 * 1000;

/// Each part with its name, in the order of the list to choose from.
pub const PARTS: [(LogPart, &str); 15] = [
    (LogPart::Murmur, "murmur"),
    (LogPart::Connections, "Connections"),
    (LogPart::Nets, "Nets"),
    (LogPart::Files, "Files"),
    (LogPart::Clipboard, "Clipboard"),
    (LogPart::Messages, "Messages"),
    (LogPart::Agents, "Agents"),
    (LogPart::Tasks, "Tasks"),
    (LogPart::Rooms, "Rooms"),
    (LogPart::Login, "Login"),
    (LogPart::Screens, "Screens"),
    (LogPart::Notices, "Notices"),
    (LogPart::Update, "Updates"),
    (LogPart::Machine, "Machines"),
    (LogPart::Other, "Other"),
];
pub const SEVERITIES: [(LogLevel, &str, &str); 4] = [
    (LogLevel::Error, "Only errors", "Something did not work."),
    (
        LogLevel::Warning,
        "Warnings and errors",
        "Also what can become a problem.",
    ),
    (LogLevel::Info, "Everything", "Also what murmur did."),
    (
        LogLevel::Detail,
        "With details",
        "Also each step. This is a lot.",
    ),
];
/// How far back, 0 for all.
pub const TIMES: [(u64, &str, &str); 4] = [
    (HOUR, "Last hour", ""),
    (24 * HOUR, "Last 24 hours", ""),
    (7 * 24 * HOUR, "Last 7 days", ""),
    (0, "All", "murmur keeps the newest records of each machine."),
];

pub fn part(part: LogPart) -> &'static str {
    let found = PARTS.iter().find(|(known, _)| *known == part);
    found.map_or("Other", |(_, name)| name)
}

/// An icon, its tone and a word, so that nothing depends on the colour.
pub fn level(level: LogLevel) -> (&'static str, Tone, &'static str) {
    match level {
        LogLevel::Error => (icons::X_CIRCLE, Tone::Bad, "Error"),
        LogLevel::Warning => (icons::WARNING, Tone::Warn, "Warning"),
        LogLevel::Info => (icons::CHECK_CIRCLE, Tone::Plain, "Information"),
        LogLevel::Detail => (icons::CIRCLE_DASHED, Tone::Plain, "Detail"),
    }
}

/// The time alone if it was today.
pub fn time(millis: u64, now: u64) -> String {
    match text::day(millis) == text::day(now) {
        true => text::clock(millis),
        false => text::local(millis, "%-d %b, %H:%M"),
    }
}

pub fn second(millis: u64) -> String {
    text::local(millis, "%H:%M:%S")
}

pub fn percent(tenths: u16) -> String {
    format!("{} %", (tenths + 5) / 10)
}

/// What the Human can do, or why nobody knows it.
pub fn fix(entry: &Entry) -> String {
    let record = &entry.record;
    if !record.fix.is_empty() {
        return text::clean(&record.fix);
    }
    match (record.level, record.code.as_str()) {
        (LogLevel::Info | LogLevel::Detail, _) => "Nothing. This is only information.".into(),
        (_, "") => NOT_KNOWN.into(),
        (_, code) => format!(
            "{NOT_KNOWN}. Type `murmur explain {}` in a terminal.",
            text::one_line(code, 60)
        ),
    }
}

/// What an agent needs to look for the cause. Each value is one line, so that no record can
/// look like another one.
pub fn for_agent(entry: &Entry) -> String {
    let record = &entry.record;
    let one = |words: &str| text::one_line(words, 1000);
    let code = one(&record.code);
    let has = |is: bool, words: String| is.then_some(words);
    let times = match record.times {
        0 | 1 => String::new(),
        times => format!(" ({times} times)"),
    };
    let lines = [
        Some("This is one record of the log of murmur. Find the cause.".to_owned()),
        Some(format!("Machine: {}", entry.machine)),
        Some(format!(
            "Time: {}",
            text::local(entry.at, "%Y-%m-%dT%H:%M:%S%:z")
        )),
        Some(format!(
            "Severity: {}. Part: {}.{}",
            level(record.level).2,
            part(record.part),
            if code.is_empty() {
                String::new()
            } else {
                format!(" Code: {code}.")
            }
        )),
        Some(format!("What: {}{times}", one(&record.text))),
        Some(format!(
            "Why: {}",
            match record.why.is_empty() {
                true => NOT_KNOWN.into(),
                false => one(&record.why),
            }
        )),
        has(
            !record.fix.is_empty(),
            format!("What to do: {}", one(&record.fix)),
        ),
        record
            .peer
            .as_ref()
            .map(|peer| format!("Other machine: {peer}")),
        has(
            !record.about.is_empty(),
            format!("Same case: {}", one(&record.about)),
        ),
        Some(format!(
            "The murmur tool `logs` shows more, and `system` shows how the machines are.{}",
            if code.is_empty() {
                String::new()
            } else {
                format!(" `murmur explain {code}` explains the code.")
            }
        )),
    ];
    lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// One of the small lines of a machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    Cpu,
    Memory,
    Disk,
    Heat,
    Battery,
}

impl Line {
    /// Three that each machine has, and its battery while it uses that, or else its heat.
    pub fn of(machine: &MachineLook) -> [Self; 4] {
        let signs = machine.signs.as_ref();
        let on_battery = signs.is_some_and(|signs| signs.battery.is_some());
        let has_heat = signs.is_some_and(|signs| signs.heat.is_some())
            || machine.points.iter().any(|point| point.heat.is_some());
        let last = match on_battery || !has_heat {
            true => Self::Battery,
            false => Self::Heat,
        };
        [Self::Cpu, Self::Memory, Self::Disk, last]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "Processor",
            Self::Memory => "Memory",
            Self::Disk => "Disk",
            Self::Heat => "Heat",
            Self::Battery => "Battery",
        }
    }

    /// In tenths of a percent, or of a degree, which ends at 100 too.
    pub fn at(self, point: &SignsPoint) -> Option<i32> {
        match self {
            Self::Cpu => Some(point.cpu.into()),
            Self::Memory => Some(point.memory.into()),
            Self::Disk => Some(point.disk.into()),
            Self::Heat => point.heat,
            Self::Battery => point.battery.map(|percent| i32::from(percent) * 10),
        }
    }

    pub fn now(self, signs: &Signs) -> Option<i32> {
        self.at(&SignsPoint {
            at: signs.at,
            cpu: signs.cpu,
            memory: signs.memory,
            disk: signs.disk,
            heat: signs.heat,
            battery: signs.battery,
        })
    }

    pub fn word(self, value: i32) -> String {
        let whole = (value + 5).div_euclid(10);
        match self {
            Self::Heat => format!("{whole} °C"),
            _ => format!("{whole} %"),
        }
    }

    pub fn is_high(self, value: i32, signs: &Signs) -> bool {
        match self {
            Self::Cpu => false,
            Self::Memory | Self::Disk => value >= 900,
            Self::Heat => signs.too_hot,
            Self::Battery => value <= 150,
        }
    }
}

/// What one machine says about the way to another one.
#[derive(Debug, PartialEq, Eq)]
pub struct Way {
    pub glyph: &'static str,
    pub tone: Tone,
    pub word: String,
    pub about: String,
}

pub fn way(from: &MachineLook, to: &murmur_core::Label, now: u64) -> Way {
    let how = from
        .to
        .iter()
        .find(|cell| cell.to == *to)
        .map(|cell| &cell.how);
    let quick = how.filter(|how| how.reached).and_then(|how| how.micros);
    let quick = quick.map(text::latency);
    let Some(how) = how.filter(|_| !from.is_old) else {
        let about = match (quick, from.at) {
            (Some(quick), Some(at)) => format!("Last: {quick}, {}", time(at, now)),
            (None, Some(at)) => format!("Last heard of {}: {}", from.machine, time(at, now)),
            (_, None) => format!("{} said nothing yet", from.machine),
        };
        return Way {
            glyph: icons::WARNING,
            tone: Tone::Warn,
            word: NOT_KNOWN.into(),
            about,
        };
    };
    if !how.reached {
        return Way {
            glyph: icons::X_CIRCLE,
            tone: Tone::Bad,
            word: "No answer".into(),
            about: match how.since {
                0 => "Not since murmur started".into(),
                since => format!("Since {}", time(since, now)),
            },
        };
    }
    let way = match how.direct {
        Some(true) => "Direct",
        Some(false) => "Not direct, through a relay",
        None => "Way not known",
    };
    let is_lossy = how.loss >= 50;
    Way {
        glyph: if is_lossy {
            icons::WARNING
        } else {
            icons::CHECK
        },
        tone: if is_lossy { Tone::Warn } else { Tone::Good },
        word: quick.unwrap_or_else(|| "Reached".into()),
        about: match is_lossy {
            true => format!("{way}, {} lost", percent(how.loss)),
            false => way.into(),
        },
    }
}
