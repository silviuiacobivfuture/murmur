//! Wishes for an agent: one for this Human, and what became of their own.

use murmur_proto::{AskedFor, StartStep, StartWish, Status, WishAnswer};

use super::{MINUTE, info, now, put};

pub fn wish(status: &mut Status, machine: &str) {
    let mut wished = info("w1", "translator", StartStep::Wished);
    wished.folder = String::new();
    wished.since = now() - 6 * MINUTE;
    wished.wish = Some(StartWish {
        by: "Ann (somebody on tablet)".into(),
        why: "The texts of the shop need a French version. <b>Today</b>, please.".into(),
    });
    put(status, machine, wished);
}

/// What this Human asked the first other one for: no, yes, and not answered yet.
pub fn asked(status: &mut Status) {
    let Some(theirs) = status.machines.iter_mut().find(|one| one.is_foreign) else {
        return;
    };
    let starts = theirs
        .facts
        .get_or_insert_default()
        .starts
        .get_or_insert_default();
    let answers = [
        ("w9", "texts", None),
        ("w8", "translator", Some(WishAnswer::Yes)),
        ("w7", "tests", Some(WishAnswer::No)),
    ];
    let all = answers.into_iter().map(|(id, name, answer)| AskedFor {
        id: id.into(),
        name: name.parse().ok(),
        since: now() - 6 * MINUTE,
        answer,
    });
    starts.asked_for = all.collect();
}
