//! For how long somebody gets something: the usual times, and any other one up to 90 days.
//! Longer than that is a decision of its own, which has a choice of its own.

use eframe::egui::Ui;

use super::give::{choice, one};
use crate::{
    kit::{Checked, Refused},
    share::words,
    text,
};

const MINUTE: u64 = 60_000;
const DAY: u64 = 1440 * MINUTE;
const MOST: u64 = 90 * DAY;

pub(super) const OTHER: &str = "Another time";
pub(super) const MISSING: &str = "Write how long first, such as 3h or 2d";

/// "3h", "90 min" or "2 days", in milliseconds and in words.
pub(super) fn read(typed: &str) -> Option<(u64, String)> {
    let typed = typed.trim().to_lowercase();
    let end = typed.find(|one: char| !one.is_ascii_digit())?;
    let (number, unit) = typed.split_at(end);
    let number: u16 = number.parse().ok()?;
    let (unit, name) = match unit.trim() {
        "m" | "min" | "minute" | "minutes" => (MINUTE, "minute"),
        "h" | "hour" | "hours" => (60 * MINUTE, "hour"),
        "d" | "day" | "days" => (DAY, "day"),
        _ => return None,
    };
    let millis = u64::from(number) * unit;
    let words = text::plural(number.into(), name, &format!("{name}s"));
    (millis > 0 && millis <= MOST).then_some((millis, words))
}

/// The field for another time, with when it ends.
pub(super) fn field(ui: &mut Ui, typed: &mut String) {
    let end = read(typed).map(|(millis, _)| words::end(text::now() + millis));
    let refused = end.is_none().then(|| Refused {
        what: "Write a number with m, h or d".into(),
        why: "For example 90m, 3h or 2d. At most 90d.".into(),
        instead: None,
    });
    let help = end.map(|end| format!("Until {end}"));
    Checked::new("length", "How long")
        .hint("3h")
        .help(help.as_deref())
        .refused(refused.as_ref())
        .show(ui, typed);
}

/// The choice with the usual times. `other` holds what was typed once that is chosen.
pub(super) fn times(
    ui: &mut Ui,
    usual: &[(Option<u64>, String)],
    millis: &mut Option<u64>,
    other: &mut Option<String>,
) {
    choice(ui, "For how long?", |ui| {
        // What was asked for can be one of the usual times, which is then there once.
        let mut is_found = other.is_some();
        for (time, name) in usual {
            let is_it = *millis == *time && !is_found;
            is_found |= is_it;
            if one(ui, false, is_it, name, "") {
                (*millis, *other) = (*time, None);
            }
        }
        if one(ui, false, other.is_some(), OTHER, "") && other.is_none() {
            *other = Some(String::new());
        }
        if let Some(typed) = other {
            field(ui, typed);
            *millis = read(typed).map(|(millis, _)| millis);
        }
    });
}

/// Nothing is sent while the time is not clear: without one it would have no end.
pub(super) fn lacks(other: Option<&String>) -> bool {
    other.is_some_and(|typed| read(typed).is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_as_people_write_it() {
        let hour = 60 * MINUTE;
        assert_eq!(read("3h"), Some((3 * hour, "3 hours".into())));
        assert_eq!(read(" 90 min "), Some((90 * MINUTE, "90 minutes".into())));
        assert_eq!(read("1 Day"), Some((DAY, "1 day".into())));
        assert_eq!(read("90d").map(|(millis, _)| millis), Some(MOST));
        for wrong in ["", "3", "h", "0h", "91d", "-3h", "3 weeks", "99999h"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn an_unclear_time_is_never_no_end() {
        assert!(lacks(Some(&String::new())) && lacks(Some(&"soon".into())));
        assert!(!lacks(Some(&"2d".into())) && !lacks(None));
    }
}
