//! How much of its subscription each Claude reported. It is kept, so that screens have the
//! last value also after murmur started again, with its age.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{AccountKind, PlanUse, PlanWindow, Told};

use crate::hub::now;

/// In the settings of the room, by Claude session.
const PLANS: &str = "plans";
const MINUTE: u64 = 60_000;
/// Claude Code knows three.
const MAX_WINDOWS: usize = 10;
const MAX_NAME: usize = 100;

type All = BTreeMap<String, PlanUse>;

fn load(engine: &Engine) -> All {
    let stored = engine.setting(PLANS).ok().flatten();
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    stored.and_then(read).unwrap_or_default()
}

fn save(engine: &Engine, all: &All) -> Result<(), EngineError> {
    let json = serde_json::to_vec(all).unwrap_or_default();
    engine.set_setting(PLANS, &json)
}

fn is_plain(window: &PlanWindow) -> bool {
    let kind = &window.kind;
    !kind.is_empty() && kind.len() <= MAX_NAME && !kind.contains(char::is_control)
}

/// The value of now, from the one before and what the Claude said.
fn next(held: &PlanUse, told: &Told, now: u64) -> PlanUse {
    let mut next = held.clone();
    if let Some(account) = &told.account {
        next.kind = AccountKind::from_claude(&account.kind);
        next.mark = match account.id.is_empty() {
            true => String::new(),
            false => blake3::hash(account.id.as_bytes()).to_hex().as_str()[..16].to_owned(),
        };
        if next.kind.has_no_plan() || next.mark != held.mark {
            next.windows.clear();
        }
    }
    let windows = told.plan.iter().flatten().filter(|one| is_plain(one));
    let windows: Vec<_> = windows.take(MAX_WINDOWS).cloned().collect();
    // Right after a start it has none, and the last ones still say something.
    if !windows.is_empty() && !next.kind.has_no_plan() {
        let answered = told.account.as_ref().and_then(|account| account.answered);
        next.at = match answered {
            // Each minute is enough. Every change goes to all machines.
            Some(at) => (at.min(now) / MINUTE * MINUTE).max(held.at),
            None if windows != held.windows => now,
            None => held.at,
        };
        next.windows = windows;
    }
    next
}

/// Returns whether something was new.
pub(super) fn note(engine: &Engine, session: &str, told: &Told) -> Result<bool, EngineError> {
    if told.plan.is_none() && told.account.is_none() {
        return Ok(false);
    }
    let mut all = load(engine);
    let held = all.get(session).cloned().unwrap_or_default();
    let next = next(&held, told, now());
    if next == held {
        return Ok(false);
    }
    all.insert(session.to_owned(), next);
    all.retain(|session, _| !engine.agents_where(|one| one == session).is_empty());
    save(engine, &all)?;
    Ok(true)
}

pub(super) fn carry(engine: &Engine, from: &str, to: &str) -> Result<(), EngineError> {
    let mut all = load(engine);
    match all.remove(from) {
        Some(one) => {
            all.insert(to.to_owned(), one);
            save(engine, &all)
        }
        None => Ok(()),
    }
}

pub(crate) fn kind_of(engine: &Engine, session: &str) -> AccountKind {
    let found = load(engine).remove(session);
    found.map_or(AccountKind::Unknown, |one| one.kind)
}

pub(super) fn facts(engine: &Engine) -> BTreeMap<Label, PlanUse> {
    let all = load(engine).into_iter();
    all.filter_map(|(session, one)| {
        let name = engine.agents_where(|known| *known == session).pop()?;
        Some((name, one))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use murmur_proto::AccountTold;

    use super::*;

    fn told(kind: &str, id: &str, percent: Option<u32>, answered: Option<u64>) -> Told {
        let window = |percent| PlanWindow {
            kind: "five_hour".into(),
            percent,
            resets: None,
        };
        Told {
            plan: Some(percent.map(window).into_iter().collect()),
            account: Some(AccountTold {
                kind: kind.into(),
                id: id.into(),
                answered,
            }),
            ..Told::default()
        }
    }

    #[test]
    fn the_last_value_stays_after_a_new_start_but_not_for_another_account() {
        let first = next(
            &PlanUse::default(),
            &told("claude.ai", "x", Some(5), None),
            90,
        );
        assert_eq!((first.at, first.windows.len()), (90, 1));
        assert_eq!(next(&first, &told("claude.ai", "x", None, None), 99), first);
        let other = next(&first, &told("claude.ai", "y", None, None), 99);
        assert!(other.windows.is_empty() && other.mark != first.mark);
        let key = next(&first, &told("api-key", "", None, None), 99);
        assert!(key.windows.is_empty() && key.kind == AccountKind::Key);
    }

    #[test]
    fn the_age_is_that_of_the_answer_and_never_in_the_future() {
        let of = |answered| {
            let told = told("claude.ai", "x", Some(5), Some(answered));
            next(&PlanUse::default(), &told, 10 * MINUTE).at
        };
        assert_eq!(of(3 * MINUTE + 5), 3 * MINUTE);
        assert_eq!(of(u64::MAX), 10 * MINUTE);
    }

    /// Claude Code keeps the account from plugins.
    #[test]
    fn without_the_account_the_plan_and_its_age_are_known() {
        let of = |answered| told("", "", Some(5), Some(answered));
        let first = next(&PlanUse::default(), &of(3 * MINUTE), 10 * MINUTE);
        assert_eq!(first.kind, AccountKind::Unknown);
        assert_eq!((first.at, first.windows.len()), (3 * MINUTE, 1));
        // The same number, said again later.
        assert_eq!(next(&first, &of(7 * MINUTE), 10 * MINUTE).at, 7 * MINUTE);
    }

    #[test]
    fn nobody_learns_the_account() {
        let one = next(
            &PlanUse::default(),
            &told("claude.ai", "person-7", Some(5), None),
            9,
        );
        let text = serde_json::to_string(&one).unwrap_or_default();
        assert!(!text.contains("person-7") && !one.mark.is_empty());
    }
}
