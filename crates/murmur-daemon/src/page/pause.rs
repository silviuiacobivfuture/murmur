//! The pause after wrong passwords on the page. What came from one address counts on all
//! machines together, so nobody gains anything by going to another one. All strangers
//! together have a limit as well, and the Human's own devices another one, so that a
//! stranger cannot keep them out.

use std::net::{IpAddr, Ipv4Addr};

use murmur_proto::{MAX_TRIES, PageTry};

/// Typing errors are free.
const FREE: u32 = 3;
const FREE_STRANGERS: u32 = 10;
const FREE_OWN: u32 = 30;
const LONGEST_SECS: u64 = 15 * 60;
const FORGET_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// Counts for addresses that are too many to keep.
const REST: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

/// How long an address has to wait now, in seconds. `others`: what the other machines of
/// the Human said.
pub(super) fn wait(
    own: &[PageTry],
    others: &[PageTry],
    (from, is_own): (IpAddr, bool),
    now: u64,
) -> Option<u64> {
    let all = || own.iter().chain(others);
    let right = |from: IpAddr| {
        let rights = all().filter(|one| one.from == from).map(|one| one.right);
        rights.max().unwrap_or(0)
    };
    // A clock that is ahead must not make the pause longer.
    let counts = |one: &&PageTry| {
        one.wrong > 0 && one.at > right(one.from) && now < one.at.saturating_add(FORGET_MILLIS)
    };
    let here = |one: &&PageTry| one.from == from;
    let alike = |one: &&PageTry| one.own == is_own;
    let left = |tries: &mut dyn Iterator<Item = &PageTry>, free: u32| {
        let (wrong, last) = tries.fold((0_u32, 0), |(wrong, last), one| {
            (wrong.saturating_add(one.wrong), last.max(one.at.min(now)))
        });
        let doublings = wrong.saturating_sub(free).min(10);
        let pause = (1_u64 << doublings).min(LONGEST_SECS);
        let until = match wrong > free {
            true => last + pause * 1000,
            false => 0,
        };
        until.saturating_sub(now)
    };
    let free = match is_own {
        true => FREE_OWN,
        false => FREE_STRANGERS,
    };
    let by_address = left(&mut all().filter(here).filter(counts), FREE);
    let by_kind = left(&mut all().filter(alike).filter(counts), free);
    let wait = by_address.max(by_kind);
    (wait > 0).then_some(wait.div_ceil(1000))
}

/// Counts a wrong one. It is counted before the password is compared.
pub(super) fn note_wrong(tries: &mut Vec<PageTry>, (from, own): (IpAddr, bool), now: u64) {
    tries.retain(|one| now < one.at.max(one.right).saturating_add(FORGET_MILLIS));
    let place = tries
        .iter()
        .position(|one| one.from == from && one.own == own);
    let before = place.map(|place| tries.remove(place));
    let (wrong, right) = before.map_or((0, 0), |one| (one.wrong, one.right));
    tries.push(PageTry {
        from,
        own,
        wrong: wrong.saturating_add(1),
        at: now.max(right + 1),
        right,
    });
    while tries.len() > MAX_TRIES {
        // The oldest address goes, and what came from it still counts for its kind.
        let Some(oldest) = tries.iter().position(|one| one.from != REST) else {
            return;
        };
        let oldest = tries.remove(oldest);
        let rest = tries
            .iter_mut()
            .find(|one| one.from == REST && one.own == oldest.own);
        match rest {
            Some(rest) => {
                rest.wrong = rest.wrong.saturating_add(oldest.wrong);
                rest.at = rest.at.max(oldest.at);
            }
            None => tries.insert(
                0,
                PageTry {
                    from: REST,
                    right: 0,
                    ..oldest
                },
            ),
        }
    }
}

/// The password was right, so what was before it were typing errors.
pub(super) fn note_right(tries: &mut Vec<PageTry>, (from, own): (IpAddr, bool), now: u64) {
    let last = tries
        .iter()
        .filter(|one| one.from == from)
        .map(|one| one.at);
    let right = now.max(last.max().unwrap_or(0));
    tries.retain(|one| one.from != from);
    tries.push(PageTry {
        from,
        own,
        wrong: 0,
        at: 0,
        right,
    });
}

#[cfg(test)]
#[path = "pause_tests.rs"]
mod tests;
