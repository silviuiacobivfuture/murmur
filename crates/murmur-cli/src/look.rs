//! Colour, symbols and time. Colour only repeats what a word already says.

use jiff::{Timestamp, tz::TimeZone};
use murmur_proto::{AgentInfo, AgentStatus, Delivery, Hold, MachineInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Strong,
    Quiet,
    /// Titles.
    Title,
    /// Something to type.
    Code,
    Good,
    Warn,
    Bad,
    /// Who or what is named. The word is always written as well.
    Agent,
    /// The agent that leads the others.
    Lead,
    /// Another Human, and what belongs to them.
    Guest,
    /// A role that is to move to another machine.
    Move,
}

impl Tone {
    /// One of the 16 colours that every terminal has, as the Human set them.
    const fn basic(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Strong => "1",
            Self::Quiet => "2",
            Self::Title => "1;36",
            Self::Code | Self::Agent => "36",
            Self::Good => "32",
            Self::Warn | Self::Move => "33",
            Self::Bad => "1;31",
            Self::Lead => "1;35",
            Self::Guest => "35",
        }
    }

    /// One of 256 colours, with its place in that table. They look the same
    /// everywhere and can be read on white and on black, which the 16 often
    /// cannot. Not true colour, which the Terminal of macOS does not know.
    const fn shade(self) -> Option<(u8, bool)> {
        Some(match self {
            Self::Plain | Self::Strong | Self::Quiet => return None,
            Self::Title => (32, true),
            Self::Code => (32, false),
            Self::Good => (28, false),
            Self::Warn => (136, false),
            Self::Bad => (196, true),
            Self::Agent => (30, false),
            Self::Lead => (98, true),
            Self::Guest => (168, false),
            Self::Move => (100, false),
        })
    }

    fn code(self, shades: bool) -> String {
        match self.shade().filter(|_| shades) {
            Some((shade, true)) => format!("1;38;5;{shade}"),
            Some((shade, false)) => format!("38;5;{shade}"),
            None => self.basic().into(),
        }
    }
}

/// How to draw for one output.
#[derive(Debug, Clone)]
pub struct Look {
    pub color: bool,
    /// The terminal knows 256 colours.
    pub shades: bool,
    /// `None` when the output is not a terminal: nothing is shortened then.
    pub width: Option<usize>,
    /// Unix milliseconds.
    pub now: u64,
    pub zone: TimeZone,
}

impl Look {
    pub fn paint(&self, tone: Tone, text: &str) -> String {
        let code = tone.code(self.shades);
        if self.color && !code.is_empty() && !text.is_empty() {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    pub fn heading(&self, text: &str) -> String {
        self.paint(Tone::Title, text) + "\n"
    }

    pub fn hint(&self, text: &str) -> String {
        let lines = crate::text::wrap(text, self.width);
        lines
            .iter()
            .map(|line| self.commands(Tone::Quiet, line) + "\n")
            .collect()
    }

    /// One line in a tone, with the commands between backticks standing out.
    pub fn commands(&self, tone: Tone, line: &str) -> String {
        let pieces: Vec<_> = line.split('`').collect();
        // A command that goes on in the next line is left as it is.
        if !self.color || pieces.len() % 2 == 0 {
            return self.paint(tone, line);
        }
        let paint = |(index, piece): (usize, &&str)| match index % 2 {
            0 => self.paint(tone, piece),
            _ => self.paint(Tone::Code, &format!("`{piece}`")),
        };
        pieces.iter().enumerate().map(paint).collect()
    }

    /// What can be typed, with what it does beside it.
    pub fn choices(&self, rows: &[(&str, &str)]) -> String {
        let widest = rows.iter().map(|(name, _)| crate::text::width(name)).max();
        let widest = widest.unwrap_or(0);
        let row = |(name, about): &(&str, &str)| {
            let gap = " ".repeat(widest - crate::text::width(name) + 2);
            format!("  {}{gap}{about}\n", self.paint(Tone::Code, name))
        };
        rows.iter().map(row).collect()
    }

    /// What speaks for and against saying yes, then what most people should do.
    pub fn weigh(&self, pros: &[&str], cons: &[&str], advice: &str) -> String {
        let rows = self.sides(pros, cons);
        format!("{rows}{}", self.hint(&format!("Recommended: {advice}")))
    }

    pub fn sides(&self, pros: &[&str], cons: &[&str]) -> String {
        let row = |mark: &str, tone, text: &&str| {
            let lines = crate::text::wrap(text, self.width.map(|width| width.saturating_sub(4)));
            let start = |index| {
                if index == 0 {
                    self.paint(tone, mark)
                } else {
                    " ".into()
                }
            };
            let lines = lines.iter().enumerate();
            lines
                .map(|(index, line)| {
                    let line = self.commands(Tone::Plain, line);
                    format!("  {} {line}\n", start(index))
                })
                .collect::<String>()
        };
        let pros = pros.iter().map(|text| row("+", Tone::Good, text));
        let cons = cons.iter().map(|text| row("-", Tone::Warn, text));
        pros.chain(cons).collect()
    }

    /// A local time, as short as it can be without being ambiguous.
    pub fn time(&self, millis: u64) -> String {
        let local = |millis: u64| {
            let time = Timestamp::from_millisecond(i64::try_from(millis).ok()?).ok()?;
            Some(time.to_zoned_datetime(self.zone.clone()))
        };
        let (Some(time), Some(now)) = (local(millis), local(self.now)) else {
            return "unknown time".into();
        };
        let format = if time.date() == now.date() {
            "%H:%M"
        } else if time.year() == now.year() {
            "%b %-d %H:%M"
        } else {
            "%Y-%m-%d %H:%M"
        };
        time.strftime(format).to_string()
    }

    /// A local day, such as 2027-01-31.
    pub fn day(&self, millis: u64) -> String {
        self.local(millis, "%Y-%m-%d")
    }

    /// A local time of a day that is named already.
    pub fn clock(&self, millis: u64) -> String {
        self.local(millis, "%H:%M")
    }

    fn local(&self, millis: u64, format: &str) -> String {
        let time = i64::try_from(millis).ok();
        let time = time.and_then(|millis| Timestamp::from_millisecond(millis).ok());
        time.map_or_else(
            || "unknown time".into(),
            |time| {
                let here = time.to_zoned_datetime(self.zone.clone());
                here.strftime(format).to_string()
            },
        )
    }

    /// In Unix milliseconds.
    pub fn now(&self) -> u64 {
        self.now
    }

    /// Empty for 0, which means that murmur was not there when it began.
    pub fn since(&self, millis: u64) -> String {
        if millis == 0 {
            return String::new();
        }
        duration(self.now.saturating_sub(millis) / 1000)
    }
}

pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        3600..86_400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// A state as symbol, word and tone.
pub type State = (&'static str, &'static str, Tone);

pub fn agent_state(machine: &MachineInfo, agent: &AgentInfo) -> State {
    // The agent's own status is stale while its machine is unreachable.
    if !machine.online && !machine.is_this {
        return ("-", "unreachable", Tone::Quiet);
    }
    match agent.status {
        AgentStatus::Idle => ("○", "idle", Tone::Good),
        AgentStatus::Working => ("●", "working", Tone::Warn),
        AgentStatus::Offline => ("-", "offline", Tone::Quiet),
    }
}

pub fn machine_state(machine: &MachineInfo) -> State {
    if machine.is_this {
        ("●", "this machine", Tone::Good)
    } else if machine.online {
        ("●", "online", Tone::Good)
    } else {
        ("-", "offline", Tone::Quiet)
    }
}

pub fn hold_state(hold: Hold) -> State {
    match hold {
        Hold::Claude => ("…", "waits until Claude is opened", Tone::Warn),
        Hold::Machine => ("…", "waits for its machine", Tone::Warn),
    }
}

pub fn delivery_state(state: Delivery) -> State {
    match state {
        Delivery::Queued => ("…", "queued", Tone::Warn),
        Delivery::Received => ("○", "received", Tone::Plain),
        Delivery::Ready => ("●", "waking agent", Tone::Plain),
        Delivery::AwaitingApproval => ("?", "awaiting approval", Tone::Warn),
        Delivery::Delivered => ("✓", "delivered", Tone::Good),
        Delivery::Rejected => ("✗", "rejected", Tone::Bad),
        Delivery::Expired => ("✗", "expired", Tone::Bad),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(color: bool) -> Look {
        Look {
            color,
            shades: false,
            width: None,
            now: 1_798_034_400_000,
            zone: TimeZone::UTC,
        }
    }

    #[test]
    fn an_unknown_beginning_is_not_1970() {
        let look = look(false);
        assert_eq!(look.since(0), "");
        assert_eq!(look.since(look.now - 90_000), "1m");
    }

    #[test]
    fn times_show_the_date_only_when_needed() {
        let look = look(false);
        assert_eq!(look.time(look.now), "14:00");
        assert_eq!(look.time(look.now - 86_400_000), "Dec 22 14:00");
        assert_eq!(look.time(0), "1970-01-01 00:00");
        assert_eq!(look.time(u64::MAX), "unknown time");
    }

    #[test]
    fn no_color_means_no_escape_codes() {
        assert_eq!(look(false).paint(Tone::Bad, "x"), "x");
        assert_eq!(look(true).paint(Tone::Bad, "x"), "\x1b[1;31mx\x1b[0m");
    }

    /// The part of the light that a colour of the table of 256 gives off.
    fn light(shade: u8) -> f64 {
        let level = |step: u8| match step {
            0 => 0.0,
            step => f64::from(55 + 40 * step) / 255.0,
        };
        let linear = |value: f64| match value {
            value if value <= 0.03928 => value / 12.92,
            value => ((value + 0.055) / 1.055).powf(2.4),
        };
        let at = shade - 16;
        let [r, g, b] = [at / 36, at / 6 % 6, at % 6].map(|step| linear(level(step)));
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn colours_can_be_read_on_light_and_dark_terminals() {
        let contrast = |a: f64, b: f64| (a.max(b) + 0.05) / (a.min(b) + 0.05);
        for tone in [
            Tone::Title,
            Tone::Code,
            Tone::Good,
            Tone::Warn,
            Tone::Bad,
            Tone::Agent,
            Tone::Lead,
            Tone::Guest,
            Tone::Move,
        ] {
            let light = light(tone.shade().unwrap().0);
            // White, black, and the dark grey of many themes.
            for ground in [1.0, 0.0, 0.013] {
                assert!(contrast(light, ground) > 3.3, "{tone:?} on {ground}");
            }
        }
    }

    #[test]
    fn commands_stand_out_and_plain_text_stays_the_same() {
        let shown = look(true).commands(Tone::Plain, "Run `murmur status` now");
        assert_eq!(shown, "Run \x1b[36m`murmur status`\x1b[0m now");
        for text in ["Run `murmur", "nothing", "`a` b"] {
            assert_eq!(look(false).commands(Tone::Quiet, text), text);
        }
        assert_eq!(
            look(true).commands(Tone::Plain, "Run `murmur"),
            "Run `murmur"
        );
    }

    #[test]
    fn choices_line_up() {
        let shown = look(false).choices(&[("a", "one"), ("long", "two")]);
        assert_eq!(shown, "  a     one\n  long  two\n");
    }
}
