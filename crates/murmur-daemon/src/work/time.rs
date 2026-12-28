//! Reads the times in a transcript.

/// Reads `2026-12-28T09:30:00.123Z`, the only form that Claude Code writes.
pub(super) fn millis(time: &str) -> Option<u64> {
    let time = time.strip_suffix('Z')?;
    let (date, time) = time.split_once('T')?;
    let (time, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let number = |text: &str| -> Option<u64> {
        let is_number = text.bytes().all(|byte| byte.is_ascii_digit());
        (is_number && text.len() <= 9).then(|| text.parse().ok())?
    };
    let mut date = date.split('-').map(number);
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut time = time.split(':').map(number);
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    let is_real = (1970..10_000).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second <= 60;
    if !is_real || date.next().is_some() || time.next().is_some() {
        return None;
    }
    let thousandths = number(format!("{fraction:0<3}").get(..3)?)?;
    // Counted in years that begin in March, so that a leap day comes last.
    let (year, month) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 1;
    let days = days.checked_sub(719_468)?;
    Some((((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 + thousandths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_read() {
        for (text, expected) in [
            ("1970-01-01T00:00:00Z", Some(0)),
            ("2000-02-29T23:59:59.5Z", Some(951_868_799_500)),
            ("2026-12-28T09:30:00.123456Z", Some(1_798_450_200_123)),
            ("2026-12-28T09:30:00", None),
            ("2026-13-01T00:00:00Z", None),
            ("0000-01-01T00:00:00Z", None),
            ("2026-12-28T09:30:00.éé Z", None),
            ("-", None),
        ] {
            assert_eq!(millis(text), expected, "{text}");
        }
    }
}
