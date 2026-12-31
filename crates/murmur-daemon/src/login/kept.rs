//! Which places are logged in. It is kept with the password, so that an update of murmur
//! asks for nothing.

use std::fmt;

use murmur_core::Diagnostic;
use serde::{Deserialize, Serialize};

use super::boot;
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, now},
    own::save as store,
};

const LOGINS: &str = "logins";
const MINUTE: u64 = 60 * 1000;
const HOUR: u64 = 60 * MINUTE;
/// How long a terminal stays without use, and any place at all.
const IDLE: u64 = 12 * HOUR;
const LONGEST: u64 = 30 * 24 * HOUR;
/// More places than anybody has open. The oldest ones go.
const MOST: usize = 64;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Kept {
    boot: Option<String>,
    all: Vec<Login>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Login {
    place: String,
    since: u64,
    used: u64,
}

impl Login {
    fn counts(&self, now: u64) -> bool {
        let within = |from: u64, limit| (from..from.saturating_add(limit)).contains(&now);
        let is_window = self.place.starts_with("window ");
        within(self.since, LONGEST) && (is_window || within(self.used, IDLE))
    }
}

impl Kept {
    fn tidy(&mut self) {
        let now = now();
        self.all.retain(|login| login.counts(now));
    }

    pub(super) fn uses(&mut self, place: &str) -> bool {
        self.tidy();
        let Some(login) = self.all.iter_mut().find(|login| login.place == place) else {
            return false;
        };
        // Not written each time.
        if now() > login.used + MINUTE {
            login.used = now();
        }
        true
    }

    pub(super) fn note(&mut self, place: String) {
        self.all.retain(|login| login.place != place);
        let (since, used) = (now(), now());
        self.all.push(Login { place, since, used });
        let extra = self.all.len().saturating_sub(MOST);
        self.all.drain(..extra);
    }

    /// One place, or all of them.
    pub(super) fn end(&mut self, place: Option<&str>) {
        self.all
            .retain(|login| place.is_some_and(|place| login.place != place));
    }
}

/// What still counts. Nothing does after the computer started again.
pub(super) fn load(house: &House) -> Result<Kept, DaemonError> {
    let boot = boot::id();
    let fresh = Kept {
        boot: boot.clone(),
        all: Vec::new(),
    };
    let Some(group) = house.own.group() else {
        return Ok(fresh);
    };
    let kept: Kept = group.with(|active| self::load_from(&active.engine))?;
    Ok(match (&kept.boot, &boot) {
        (Some(before), Some(now)) if boot::is_same(before, now) => Kept { boot, ..kept },
        _ => fresh,
    })
}

fn load_from(engine: &murmur_engine::Engine) -> Result<Kept, DaemonError> {
    crate::own::load(engine, LOGINS)
}

/// To another group that this machine is about to be in.
pub(crate) fn copy(before: &Hub, after: &Hub) -> Result<(), DaemonError> {
    let kept = before.with(|active| load_from(&active.engine))?;
    after.with(|active| store(&active.engine, LOGINS, &kept))
}

pub(super) fn save(house: &House, kept: &Kept) -> Result<(), DaemonError> {
    match house.own.group() {
        Some(group) => group.with(|active| store(&active.engine, LOGINS, kept)),
        None => Ok(()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginError {
    /// Nobody is logged in here.
    Needed,
    /// It wants the password each time.
    Password,
    /// A Claude asked, or something that it started.
    Agent,
    NoPassword,
}

impl fmt::Display for LoginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Needed => "you are not logged in here",
            Self::Password => "this needs your murmur password",
            Self::Agent => "only the Human can do this, and a Claude asked",
            Self::NoPassword => "murmur has no password yet",
        })
    }
}

impl std::error::Error for LoginError {}

impl Diagnostic for LoginError {
    fn code(&self) -> &'static str {
        match self {
            Self::Needed => "login.needed",
            Self::Password => "login.password",
            Self::Agent => "login.agent",
            Self::NoPassword => "password.none",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Needed => {
                "a login counts for one terminal or window, until the computer restarts"
            }
            Self::Password => "somebody else could sit at your open computer",
            Self::Agent => "an agent runs commands too, and must not decide in your name",
            Self::NoPassword => "you were only invited so far, so nobody chose one here",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Needed => "run `murmur login`; a script uses `--password-stdin`",
            Self::Password => "enter your murmur password",
            Self::Agent => "do this in the window or another terminal",
            Self::NoPassword => "run `murmur password` to choose one",
        }
        .into()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn aged(place: &str, since: u64, used: u64) -> Login {
        Login {
            place: place.into(),
            since: now() - since,
            used: now() - used,
        }
    }

    #[test]
    fn a_terminal_ends_when_nobody_uses_it_and_a_window_after_a_month() {
        let counts = |login: Login| login.counts(now());
        assert!(counts(aged("terminal 1 a", 20 * HOUR, 11 * HOUR)));
        assert!(!counts(aged("terminal 1 a", 20 * HOUR, 12 * HOUR)));
        assert!(counts(aged("window a", 29 * 24 * HOUR, 29 * 24 * HOUR)));
        assert!(!counts(aged("window a", 30 * 24 * HOUR, 0)));
        // The clock went back a year.
        let ahead = Login {
            place: "window a".into(),
            since: now() + LONGEST,
            used: now(),
        };
        assert!(!counts(ahead));
    }

    #[test]
    fn each_place_ends_by_itself_or_with_all() {
        let mut kept = Kept::default();
        kept.note("terminal 1 a".into());
        kept.note("window b".into());
        assert!(kept.uses("terminal 1 a") && !kept.uses("terminal 1 b"));
        kept.end(Some("terminal 1 a"));
        assert!(!kept.uses("terminal 1 a") && kept.uses("window b"));
        kept.end(None);
        assert!(!kept.uses("window b"));
        for number in 0..MOST + 3 {
            kept.note(format!("window {number}"));
        }
        assert_eq!(kept.all.len(), MOST);
        assert!(!kept.uses("window 0"));
    }

    #[test]
    fn this_computer_has_one_mark_until_it_restarts() {
        let (before, now) = (boot::id().unwrap(), boot::id().unwrap());
        assert!(boot::is_same(&before, &now));
    }
}
