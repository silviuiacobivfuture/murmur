//! The time of one task: when it is due, where its time went, and which checks ran on
//! which commit. The page has the same words in `task-time.js`.

use eframe::egui::Ui;
use murmur_proto::{Priority, SpentOn, TaskInfo, TaskTime, day_of, long};

use super::task::part;
use crate::{
    icons, kit,
    text::{self, clean},
    theme::{self, Tone},
};

pub const WRITTEN: &str = "Written, not tested";
const WRITTEN_TIP: &str = "Its agent wrote it. Its tests did not run yet.";

/// In place of its state in a list.
pub fn short(task: &TaskInfo) -> Option<String> {
    let is_open = task.state.is_open();
    let time = of_time(task);
    // Only these two change what anybody does next.
    let word = match task.place.priority {
        Priority::Urgent if is_open => "urgent",
        Priority::High if is_open => "high priority",
        _ => return time,
    };
    let time = time.unwrap_or_else(|| super::tasks::state(task.state).word.into());
    Some(format!("{time}, {word}"))
}

fn of_time(task: &TaskInfo) -> Option<String> {
    let (time, now) = (&task.place.time, text::now());
    let is_open = task.state.is_open();
    let due = time.due.filter(|_| is_open).map(|due| {
        let day = day_of(due);
        match time.is_late(now) {
            true => format!("late, due {day}"),
            false => format!("due {day}"),
        }
    });
    let written = (time.written.is_some() && is_open).then_some(WRITTEN);
    match (written, due) {
        (None, None) => None,
        (Some(written), None) => Some(written.to_owned()),
        (None, Some(due)) => {
            let state = super::tasks::state(task.state).word;
            Some(format!("{state}, {due}"))
        }
        (Some(written), Some(due)) => Some(format!("{written}, {due}")),
    }
}

pub fn badges(ui: &mut Ui, task: &TaskInfo) {
    let (time, now) = (&task.place.time, text::now());
    if !task.state.is_open() {
        return;
    }
    let priority = task.place.priority;
    if !priority.is_none() {
        let (glyph, tone) = match priority {
            Priority::Urgent | Priority::High => (icons::ARROW_UP, Tone::Warn),
            Priority::Low => (icons::ARROW_DOWN, Tone::Plain),
            Priority::Medium | Priority::None => (icons::ARROWS_DOWN_UP, Tone::Plain),
        };
        kit::badge(ui, glyph, &format!("{} priority", priority.word()), tone);
    }
    if time.written.is_some() {
        kit::badge(ui, icons::HOURGLASS, WRITTEN, Tone::Warn).on_hover_text(WRITTEN_TIP);
    }
    if time.is_late(now) {
        kit::badge(ui, icons::WARNING, "Late", Tone::Bad);
    } else if time.is_nearly_late(now) {
        kit::badge(ui, icons::CLOCK, "Nearly late", Tone::Warn);
    }
}

/// When it is due, and how much time is left.
fn due(time: &TaskTime, now: u64, is_open: bool) -> Option<String> {
    let due = time.due?;
    let left = match due.checked_sub(now) {
        _ if !is_open => String::new(),
        Some(left) => format!(", {} left", long(left)),
        None => format!(", late for {}", long(now - due)),
    };
    Some(format!("{}{left}", day_of(due)))
}

fn expected(time: &TaskTime, now: u64) -> Option<String> {
    let over = match time.is_over(now) {
        true => ". It takes longer than expected",
        false => "",
    };
    match (time.expect, time.usual) {
        (Some(expect), _) => Some(format!("{}{over}", long(expect))),
        (None, Some(usual)) => Some(format!("usually {}{over}", long(usual))),
        (None, None) => None,
    }
}

pub fn show(ui: &mut Ui, task: &TaskInfo) {
    let (time, now) = (&task.place.time, text::now());
    let is_open = task.state.is_open();
    let spent = time.spent_until(now);
    let mut lines = Vec::new();
    lines.extend(due(time, now, is_open).map(|words| ("Due", words)));
    lines.extend(expected(time, now).map(|words| ("Should take", words)));
    if let Some(written) = time.written.filter(|_| is_open) {
        let commit = time.commit.as_deref().map(clean);
        let commit = commit.map_or_else(String::new, |commit| format!(", commit {commit}"));
        let since = long(now.saturating_sub(written));
        lines.push((WRITTEN, format!("for {since}{commit}")));
    }
    let of = |on: SpentOn| (spent.on(on) > 0).then(|| (on.word(), long(spent.on(on))));
    lines.extend(SpentOn::ALL.into_iter().filter_map(of));
    if lines.is_empty() {
        return;
    }
    part(ui, "Time", |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (name, words) in lines {
            kit::labelled_in(ui, 140.0, name, |ui| {
                kit::text(ui, words, theme::medium(theme::BODY), None);
            });
        }
    });
    checks(ui, time);
}

/// A check of the same commit need not run again, so the commit is shown.
fn checks(ui: &mut Ui, time: &TaskTime) {
    if time.checks.is_empty() {
        return;
    }
    part(ui, "Checks that ran", |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        for run in time.checks.iter().rev() {
            let (glyph, tone, how) = match run.passed {
                true => (icons::CHECK_CIRCLE, Tone::Good, "Passed"),
                false => (icons::WARNING, Tone::Bad, "Failed"),
            };
            let seen = match run.seen {
                true => "murmur saw it",
                false => "its agent says so",
            };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kit::icon(ui, glyph, theme::ICON_LIST, tone);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    kit::sentence(ui, &format!("`{}`", clean(&run.command).replace('`', "'")));
                    let words = format!("{how} on {}, {seen}", clean(&run.commit));
                    kit::small(ui, format!("{words}, {}", text::when(run.at, text::now())))
                        .on_hover_text(text::exact(run.at));
                });
            });
        }
        kit::small(
            ui,
            "A check that passed counts until the commit changes. It need not run again.",
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3_600_000;

    #[test]
    fn a_due_date_says_how_much_is_left() {
        let day = murmur_proto::day_end("2027-01-05").unwrap_or_default();
        let time = TaskTime {
            due: Some(day),
            expect: Some(2 * HOUR),
            ..TaskTime::default()
        };
        let said = |now, is_open| due(&time, now, is_open).unwrap_or_default();
        assert_eq!(said(day - HOUR, true), "2027-01-05, 1 h left");
        assert_eq!(said(day + HOUR, true), "2027-01-05, late for 1 h");
        assert_eq!(said(day + HOUR, false), "2027-01-05");
        assert_eq!(expected(&time, 0).as_deref(), Some("2 h"));
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/views/task-time.js");
        let list = include_str!("../../../murmur-web/page/views/tasks.js");
        assert!(list.contains(&format!("'{WRITTEN}'")));
        for words in [
            WRITTEN_TIP,
            "Nearly late",
            " priority`",
            "It takes longer than expected",
            "murmur saw it",
            "its agent says so",
            "A check that passed counts until the commit changes. It need not run again.",
        ] {
            assert!(page.contains(words), "{words}");
        }
        for one in Priority::ALL {
            assert!(page.contains(&format!("'{}'", one.word())), "{one:?}");
        }
        for on in SpentOn::ALL {
            assert!(page.contains(&format!("'{}'", on.word())), "{on:?}");
        }
    }
}
