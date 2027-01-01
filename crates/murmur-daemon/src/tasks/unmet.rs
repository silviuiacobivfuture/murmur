//! What Plane did not take, for the agent that did it. What murmur did by itself is
//! for the lead. The Human finds theirs in the Inbox and on the task.

use murmur_core::Address;
use murmur_engine::{Engine, Unmet};
use murmur_proto::EntryId;

use super::tell;

/// What this agent does not know yet, and all that it knows then.
pub(super) fn news(
    engine: &Engine,
    known: &[EntryId],
    me: &Address,
    leads: bool,
) -> (Vec<String>, Vec<EntryId>) {
    let is_mine = |one: &Unmet| match one.is_murmurs {
        true => leads,
        false => one.by.as_ref() == Some(me),
    };
    let mine: Vec<_> = engine.unmet().into_iter().filter(is_mine).collect();
    let new = mine.iter().filter(|one| !known.contains(&one.act));
    let lines = new.map(said).collect();
    (lines, mine.iter().map(|one| one.act).collect())
}

fn said(one: &Unmet) -> String {
    let (key, what) = (&one.task.key, &one.what);
    // It can hold what Plane answered, which anybody may have written.
    let why = tell::said(&one.why);
    let next = match (one.is_unmade, one.is_murmurs) {
        (true, _) => "It is in no list. Create it again, or tell the Human.".to_owned(),
        (false, true) => format!(
            "murmur did that by itself, and it is still in \"{}\". Tell the Human if it \
             does not go on.",
            one.task.state.word()
        ),
        (false, false) => format!(
            "It is still in \"{}\". Read it again, then try again or tell the Human.",
            one.task.state.word()
        ),
    };
    format!("{key}: {what} The reason: {why}. {next}")
}
