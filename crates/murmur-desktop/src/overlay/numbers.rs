//! Sizes and times as people read them.

const UNITS: [(u64, &str); 4] = [
    (1_000_000_000_000, "TB"),
    (1_000_000_000, "GB"),
    (1_000_000, "MB"),
    (1_000, "KB"),
];

fn unit(bytes: u64) -> (u64, &'static str) {
    let found = UNITS.into_iter().find(|(unit, _)| bytes >= *unit);
    found.unwrap_or((1, "B"))
}

fn number(bytes: u64, unit: u64) -> String {
    let value = bytes as f64 / unit as f64;
    match value < 10.0 && unit > 1 {
        true => format!("{value:.1}"),
        false => format!("{value:.0}"),
    }
}

pub(super) fn size(bytes: u64) -> String {
    let (unit, word) = unit(bytes);
    format!("{} {word}", number(bytes, unit))
}

/// Both numbers in the unit of the larger one.
pub(super) fn amount(done: u64, total: u64) -> String {
    let (unit, word) = unit(total);
    match done >= total {
        true => size(total),
        false => format!("{} of {} {word}", number(done, unit), number(total, unit)),
    }
}

pub(super) fn time(seconds: u64) -> String {
    match seconds {
        0..=4 => "a few seconds".into(),
        5..=59 => format!("{} s", seconds.div_ceil(5) * 5),
        60..=5_399 => format!("{} min", (seconds + 30) / 60),
        _ => format!("{} h", (seconds + 1_800) / 3_600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        assert_eq!(amount(1_200_000_000, 3_400_000_000), "1.2 of 3.4 GB");
        assert_eq!(amount(5, 5), "5 B");
        assert_eq!(size(48_000_000), "48 MB");
        assert_eq!(time(2), "a few seconds");
        assert_eq!(time(41), "45 s");
        assert_eq!(time(70), "1 min");
        assert_eq!(time(7_200), "2 h");
    }
}
