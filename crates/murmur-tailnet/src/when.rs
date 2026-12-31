//! Reads the times that the Tailscale client writes.

use serde::{Deserialize, Deserializer};

/// Unix milliseconds of a time like `2026-03-04T05:06:07.5Z`. The client writes
/// year 1 for "never", which gives `None`, as does anything else.
pub(crate) fn millis(text: &str) -> Option<u64> {
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    // The client writes UTC. Another offset would be a guess.
    let time = time.strip_suffix('Z')?;
    let (clock, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let mut clock = clock.split(':').map(str::parse::<i64>);
    let (hour, minute, second) = (
        clock.next()?.ok()?,
        clock.next()?.ok()?,
        clock.next()?.ok()?,
    );
    let in_range = (1..=12).contains(&month) && (1..=31).contains(&day);
    if !in_range || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let thousandths: String = fraction.chars().chain("000".chars()).take(3).collect();
    let thousandths = thousandths.parse::<i64>().ok()?;
    // Days since 1970, counted in years that begin in March.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    u64::try_from(seconds * 1000 + thousandths)
        .ok()
        .filter(|at| *at > 0)
}

pub(crate) fn optional<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u64>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;
    Ok(text.as_deref().and_then(millis))
}

#[cfg(test)]
mod tests {
    use super::millis;

    #[test]
    fn times_of_the_client_become_milliseconds() {
        assert_eq!(millis("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(millis("2000-03-01T00:00:00Z"), Some(951_868_800_000));
        assert_eq!(
            millis("2024-02-29T12:30:15.352405243Z"),
            Some(1_709_209_815_352)
        );
        assert_eq!(millis("2026-12-31T10:48:14.5Z"), Some(1_798_714_094_500));
    }

    #[test]
    fn never_and_nonsense_are_no_time() {
        for none in [
            "0001-01-01T00:00:00Z",
            "",
            "soon",
            "2026-13-01T00:00:00Z",
            "2026-01-01T00:00:00+02:00",
            "2026-01-01",
        ] {
            assert_eq!(millis(none), None, "{none}");
        }
    }
}
