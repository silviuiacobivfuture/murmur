//! Moments and days as Plane writes them.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::PlaneError;

const DAY: i64 = 86_400;
const MICROS: i64 = 1_000_000;

/// A moment by the clock of the Plane server, exact to the microsecond, which is
/// how exact Plane is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment(i64);

impl Moment {
    /// From microseconds since 1970.
    pub fn from_micros(micros: i64) -> Self {
        Self(micros)
    }

    /// Microseconds since 1970.
    pub fn micros(self) -> i64 {
        self.0
    }

    pub(crate) fn before(self, seconds: i64) -> Self {
        Self(self.0.saturating_sub(seconds.saturating_mul(MICROS)))
    }
}

/// A day, such as when a work item is due.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// `None` if there is no such day.
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        (1..=9999).contains(&year).then_some(())?;
        (1..=days)
            .contains(&day)
            .then_some(Self { year, month, day })
    }

    /// Days since 1970, by Howard Hinnant's algorithm for the civil calendar.
    fn since_1970(self) -> i64 {
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let of_era = year.rem_euclid(400);
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
    }
}

/// The digits of a number that has exactly this length.
fn digits(text: &str) -> Option<u32> {
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

fn date(text: &str) -> Option<Date> {
    if text.len() != 10 || text.get(4..5)? != "-" || text.get(7..8)? != "-" {
        return None;
    }
    Date::new(
        digits(text.get(..4)?)?.try_into().ok()?,
        digits(text.get(5..7)?)?.try_into().ok()?,
        digits(text.get(8..)?)?.try_into().ok()?,
    )
}

fn hours_and_minutes(text: &str) -> Option<i64> {
    let hours = digits(text.get(..2)?)?;
    let minutes = digits(text.get(3..5)?)?;
    let is_valid = text.len() == 5 && text.get(2..3)? == ":" && hours < 24 && minutes < 60;
    is_valid.then_some(i64::from(hours * 60 + minutes) * 60)
}

fn moment(text: &str) -> Option<Moment> {
    let day = date(text.get(..10)?)?;
    if !matches!(text.get(10..11)?, "T" | "t" | " ") {
        return None;
    }
    let rest = text.get(11..)?;
    let (time, offset) = match rest.strip_suffix(['Z', 'z']) {
        Some(time) => (time, 0),
        None => {
            let at = rest.rfind(['+', '-'])?;
            let (time, offset) = rest.split_at_checked(at)?;
            let seconds = hours_and_minutes(offset.get(1..)?)?;
            (
                time,
                if offset.starts_with('-') {
                    -seconds
                } else {
                    seconds
                },
            )
        }
    };
    let (time, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let seconds = digits(time.get(6..)?)?;
    if time.len() != 8 || time.get(5..6)? != ":" || seconds > 60 || fraction.len() > 9 {
        return None;
    }
    let micros = digits(format!("{fraction:0<6}").get(..6)?)?;
    let seconds = day.since_1970() * DAY + hours_and_minutes(time.get(..5)?)? + i64::from(seconds);
    digits(fraction)?;
    Some(Moment((seconds - offset) * MICROS + i64::from(micros)))
}

impl FromStr for Moment {
    type Err = PlaneError;

    /// Reads a moment such as `2026-01-14T09:22:41.478363Z` or `...+02:00`. Plane
    /// writes it in the time zone of whoever owns the key.
    fn from_str(text: &str) -> Result<Self, PlaneError> {
        moment(text).ok_or(PlaneError::Input(
            "a moment looks like 2026-01-14T09:22:41Z",
        ))
    }
}

impl FromStr for Date {
    type Err = PlaneError;

    fn from_str(text: &str) -> Result<Self, PlaneError> {
        date(text).ok_or(PlaneError::Input("a day looks like 2026-01-14"))
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seconds = self.0.div_euclid(MICROS);
        let days = seconds.div_euclid(DAY) + 719_468;
        let era = days.div_euclid(146_097);
        let of_era = days.rem_euclid(146_097);
        let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted = (5 * of_year + 2) / 153;
        let day = of_year - (153 * shifted + 2) / 5 + 1;
        let month = (shifted + 2) % 12 + 1;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        let time = seconds.rem_euclid(DAY);
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:06}Z",
            time / 3600,
            time / 60 % 60,
            time % 60,
            self.0.rem_euclid(MICROS)
        )
    }
}

macro_rules! as_text {
    ($($type:ty),*) => {$(
        impl fmt::Debug for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }

        impl Serialize for $type {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                text.parse().map_err(|_| de::Error::custom("not a time"))
            }
        }
    )*};
}

as_text!(Moment, Date);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_in_any_time_zone_are_compared() {
        let utc: Moment = "2026-01-14T09:22:41.478363Z".parse().unwrap();
        assert_eq!(utc.micros(), 1_768_382_561_478_363);
        assert_eq!(utc.to_string(), "2026-01-14T09:22:41.478363Z");
        for same in [
            "2026-01-14T11:22:41.478363+02:00",
            "2026-01-13T23:52:41.478363-09:30",
        ] {
            assert_eq!(same.parse::<Moment>().unwrap(), utc, "{same}");
        }
        let whole: Moment = "2026-01-14T09:22:41Z".parse().unwrap();
        assert_eq!(utc.micros() - whole.micros(), 478_363);
        for text in [
            "1970-01-01T00:00:00.000000Z",
            "2024-02-29T23:59:59.000001Z",
            "1969-12-31T23:59:59.999999Z",
            "2000-03-01T00:00:00.500000Z",
        ] {
            assert_eq!(text.parse::<Moment>().unwrap().to_string(), text);
        }
    }

    #[test]
    fn nonsense_is_refused() {
        for bad in [
            "",
            "2026",
            "2026-01-14",
            "2026-13-01T00:00:00Z",
            "2026-01-14T25:00:00Z",
            "2026-01-14T00:00:00",
            "2026-01-14T00:00:0éZ",
            "2026-01-14T00:00:00.+02:00",
            "ééééééééééééé",
        ] {
            assert!(bad.parse::<Moment>().is_err(), "{bad}");
        }
        assert!(Date::new(2026, 2, 29).is_none() && Date::new(2024, 2, 29).is_some());
        for bad in ["2026-1-14", "+026-01-14", "2026-01-14Z", "0000-01-01"] {
            assert!(bad.parse::<Date>().is_err(), "{bad}");
        }
    }
}
