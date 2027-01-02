//! Time and tasks: when a task is due, how long it should take, where its time went, and
//! which checks ran on which commit.

use murmur_core::Address;
use serde::{Deserialize, Serialize};

use crate::Estimate;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// A task is nearly late when less than this is left.
const SOON: u64 = 2 * HOUR;
/// News of a task that is in work are old after this time.
pub const STALE_MILLIS: u64 = HOUR;
/// Of a task, the latest.
pub const MAX_CHECK_RUNS: usize = 8;
/// The longest that somebody can expect a task to take: 60 days.
pub const MAX_EXPECT_MILLIS: u64 = 60 * DAY;

/// Where the time of a task goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpentOn {
    /// Nobody could go on, or nobody did.
    Waiting,
    Work,
    /// It was written. This is until its tests ended, with the wait for a turn.
    Test,
    Review,
    /// It waited for the Human.
    You,
}

impl SpentOn {
    pub const ALL: [Self; 5] = [
        Self::Waiting,
        Self::Work,
        Self::Test,
        Self::Review,
        Self::You,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting",
            Self::Work => "Work",
            Self::Test => "Test",
            Self::Review => "Review",
            Self::You => "Waiting for you",
        }
    }
}

/// In milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spent {
    pub waiting: u64,
    pub work: u64,
    pub test: u64,
    pub review: u64,
    pub you: u64,
}

impl Spent {
    pub fn on(&self, what: SpentOn) -> u64 {
        match what {
            SpentOn::Waiting => self.waiting,
            SpentOn::Work => self.work,
            SpentOn::Test => self.test,
            SpentOn::Review => self.review,
            SpentOn::You => self.you,
        }
    }

    pub fn add(&mut self, what: SpentOn, millis: u64) {
        let sum = match what {
            SpentOn::Waiting => &mut self.waiting,
            SpentOn::Work => &mut self.work,
            SpentOn::Test => &mut self.test,
            SpentOn::Review => &mut self.review,
            SpentOn::You => &mut self.you,
        };
        *sum = sum.saturating_add(millis);
    }

    pub fn all(&self) -> u64 {
        SpentOn::ALL.iter().map(|what| self.on(*what)).sum()
    }
}

/// A check that an agent ran, and on what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckRun {
    pub command: String,
    /// The commit that the files were at.
    pub commit: String,
    pub passed: bool,
    /// In Unix milliseconds.
    pub at: u64,
    #[serde(default)]
    pub by: Option<Address>,
    /// murmur saw the command end well itself. Else it is only the word of the agent.
    #[serde(default)]
    pub seen: bool,
}

/// The time of a task. Times are in Unix milliseconds, and lengths in milliseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskTime {
    /// The end of the day on which it is due.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<u64>,
    /// The end of the day on which the work began, or should begin if that is a later one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u64>,
    /// How long the work should take, if somebody said so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expect: Option<u64>,
    /// The same in Plane, if its project uses estimates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate: Option<Estimate>,
    /// How long work usually takes in its project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usual: Option<u64>,
    /// Since when it is written and not tested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written: Option<u64>,
    /// The commit with what is written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// What is over.
    pub spent: Spent,
    /// What goes on, and since when.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now: Option<(SpentOn, u64)>,
    /// The latest last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CheckRun>,
}

impl TaskTime {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// With what goes on now.
    pub fn spent_until(&self, now: u64) -> Spent {
        let mut spent = self.spent;
        if let Some((what, since)) = self.now {
            spent.add(what, now.saturating_sub(since));
        }
        spent
    }

    /// How long the work should take: what somebody said, or what is usual.
    pub fn expected(&self) -> Option<u64> {
        self.expect.or(self.usual)
    }

    /// Half of all tasks take longer than usual, so that alone says nothing.
    fn limit(&self) -> Option<u64> {
        let usual = self.usual.map(|usual| usual.saturating_mul(3).max(SOON));
        self.expect.or(usual)
    }

    /// Whether the work takes longer than expected.
    pub fn is_over(&self, now: u64) -> bool {
        let spent = self.spent_until(now);
        self.limit()
            .is_some_and(|limit| spent.work + spent.test > limit)
    }

    pub fn is_late(&self, now: u64) -> bool {
        self.due.is_some_and(|due| due <= now)
    }

    /// Less time is left than the work still needs, or only a few hours.
    pub fn is_nearly_late(&self, now: u64) -> bool {
        let spent = self.spent_until(now);
        let rest = self
            .expected()
            .map_or(0, |all| all.saturating_sub(spent.work + spent.test));
        self.due
            .is_some_and(|due| due > now && due - now < rest.max(SOON))
    }
}

/// Where the time of a project went, over the tasks of the last days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowTime {
    /// How many tasks are in it.
    pub tasks: usize,
    pub spent: Spent,
    /// What cost the most time besides the work itself.
    #[serde(default)]
    pub loss: Option<Loss>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loss {
    pub on: SpentOn,
    pub ms: u64,
    /// Of all the time.
    pub percent: u8,
    /// In plain words: what it was, and what helps.
    pub words: String,
    pub fix: String,
}

impl FlowTime {
    /// `None` if there is nothing to add up.
    pub fn of(tasks: impl Iterator<Item = Spent>) -> Option<Self> {
        let (mut spent, mut count) = (Spent::default(), 0);
        for one in tasks.filter(|one| one.all() > 0) {
            count += 1;
            for what in SpentOn::ALL {
                spent.add(what, one.on(what));
            }
        }
        (count > 0).then(|| Self {
            tasks: count,
            spent,
            loss: loss(&spent),
        })
    }
}

fn loss(spent: &Spent) -> Option<Loss> {
    let others = SpentOn::ALL.into_iter().filter(|on| *on != SpentOn::Work);
    let on = others.max_by_key(|on| spent.on(*on))?;
    let (ms, all) = (spent.on(on), spent.all());
    // A minute here and there is no loss.
    if ms < MINUTE {
        return None;
    }
    let percent = u8::try_from(u128::from(ms) * 100 / u128::from(all.max(1))).unwrap_or(100);
    let time = long(ms);
    let (words, fix) = match on {
        SpentOn::Waiting | SpentOn::Work => (
            format!("Tasks waited {time} for somebody to work on them."),
            "Let more agents work, or begin fewer tasks at once.",
        ),
        SpentOn::Test => (
            format!("Written tasks needed {time} until their tests ended."),
            "Let more agents test at once, or make the tests faster.",
        ),
        SpentOn::Review => (
            format!("Finished tasks needed {time} until their review ended."),
            "Give more agents the role reviewer.",
        ),
        SpentOn::You => (
            format!("Tasks waited {time} for you."),
            "Look at \"Your turn\" more often, or let the reviewer finish tasks.",
        ),
    };
    Some(Loss {
        on,
        ms,
        percent,
        words,
        fix: fix.into(),
    })
}

/// How long something is, in words: "1 h 20 min".
pub fn long(millis: u64) -> String {
    let (days, hours, minutes) = (millis / DAY, millis % DAY / HOUR, millis % HOUR / MINUTE);
    let part = |count: u64, unit: &str| (count > 0).then(|| format!("{count} {unit}"));
    let parts = match (days, hours) {
        (0, 0) => [part(minutes, "min"), None],
        (0, _) => [part(hours, "h"), part(minutes, "min")],
        (1, _) => [part(1, "day"), part(hours, "h")],
        _ => [part(days, "days"), part(hours, "h")],
    };
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    match parts.is_empty() {
        true => "less than a minute".into(),
        false => parts.join(" "),
    }
}

/// What somebody typed: "90m", "2h" or "1d". `None` if it is something else.
pub fn length_of(typed: &str) -> Option<u64> {
    let typed = typed.trim();
    let (end, unit) = typed.char_indices().next_back()?;
    let minutes = match unit {
        'm' => 1,
        'h' => 60,
        'd' => 24 * 60,
        _ => return None,
    };
    let count: u64 = typed.get(..end)?.trim_end().parse().ok()?;
    let length = count.checked_mul(minutes * MINUTE)?;
    (1..=MAX_EXPECT_MILLIS).contains(&length).then_some(length)
}

/// As somebody types it, the other way of `length_of`.
pub fn length_typed(millis: u64) -> String {
    match millis / MINUTE {
        minutes if minutes > 0 && minutes % (24 * 60) == 0 => format!("{}d", minutes / (24 * 60)),
        minutes if minutes > 0 && minutes % 60 == 0 => format!("{}h", minutes / 60),
        minutes => format!("{}m", minutes.max(1)),
    }
}

/// Such as 2027-01-05, by UTC. A day has no time zone, so it is the same on all machines.
pub fn day_of(millis: u64) -> String {
    // By Howard Hinnant's algorithm for the civil calendar.
    let days = millis / DAY + 719_468;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    format!(
        "{:04}-{month:02}-{day:02}",
        days / 146_097 * 400 + year + next
    )
}

/// The end of a day such as 2027-01-05. `None` if it is no day.
pub fn day_end(day: &str) -> Option<u64> {
    let mut parts = day.trim().splitn(3, '-').map(|part| {
        let is_number = part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse::<u64>().ok().filter(|_| is_number)
    });
    let (year, month, date) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    let early = u64::from(month <= 2);
    let (era, of_era) = ((year - early) / 400, (year - early) % 400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + date - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let end = (days.checked_sub(719_468)? + 1) * DAY - 1;
    // There is no 30 February.
    (day_of(end) == format!("{year:04}-{month:02}-{date:02}")).then_some(end)
}

/// The latest run of a check on a commit, if it passed. Then it need not run again, since
/// nothing that it looks at is different.
pub fn still_valid<'a>(
    runs: impl Iterator<Item = &'a CheckRun>,
    command: &str,
    commit: &str,
) -> Option<&'a CheckRun> {
    let commit = commit.trim();
    let is_same = |run: &&CheckRun| {
        run.command.trim() == command.trim() && is_same_commit(&run.commit, commit)
    };
    let last = runs.filter(is_same).max_by_key(|run| run.at)?;
    last.passed.then_some(last)
}

/// Git shortens commits, and not always to the same length.
fn is_same_commit(one: &str, other: &str) -> bool {
    let shorter = one.len().min(other.len());
    let start = |text: &str| text.get(..shorter).map(str::to_ascii_lowercase);
    shorter >= 7 && start(one) == start(other)
}

/// Whether it looks like a commit. Nothing else tells that the files are the same.
pub fn is_commit(text: &str) -> bool {
    (7..=64).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests;
