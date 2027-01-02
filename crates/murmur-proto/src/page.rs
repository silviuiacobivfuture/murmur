//! The page, which each of the Human's machines answers for at its own address. One
//! serves it, and the others send the browser there.

use std::net::IpAddr;

use murmur_core::{Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{PhoneId, Secret};

/// A device that did not open the page for this long has to sign in again.
pub const SIGNED_IN_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;
/// A new sign-in is shown for this long, unless the Human says something about it.
pub const NEW_SIGN_IN_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Of these no more than the newest are told.
pub const MAX_SIGN_INS: usize = 32;
/// Addresses from which somebody tried a wrong password, on one machine.
pub const MAX_TRIES: usize = 64;

/// About the page and who is signed in there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum PageAsk {
    /// By the page only: somebody typed the password of murmur there. The page lets the
    /// device in if this is right.
    SignIn {
        password: Secret,
        name: Label,
        from: IpAddr,
    },
    /// Which machine serves the page. `None`: murmur picks.
    Move { to: Option<Label> },
    /// A machine that never serves it.
    Never { machine: Label, never: bool },
    /// "That was me": the notice about this sign-in goes, on all machines.
    Known { device: PhoneId },
    /// Signs out all devices, except this one.
    EndAll {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keep: Option<PhoneId>,
    },
}

/// What the Human wants, the same on all of their machines. The latest choice wins.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PageChoice {
    pub on: bool,
    /// By its key in the group. `None`: murmur picks.
    pub machine: Option<MachineId>,
    pub never: Vec<MachineId>,
}

impl Default for PageChoice {
    fn default() -> Self {
        Self {
            on: true,
            machine: None,
            never: Vec::new(),
        }
    }
}

/// How good a machine is for the page, and since when it has it. In `RoleFacts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageRank {
    /// Since when it serves the page, in Unix milliseconds. 0 if it does not.
    pub since: u64,
    /// It has a battery, so it is one that is closed and carried away.
    pub portable: bool,
    /// How many of the Human's other machines it reaches.
    pub reaches: usize,
    /// Since when murmur runs there.
    pub up: u64,
}

/// What a machine tells the Human's other ones about the page. Only in their group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageFacts {
    /// With the time of the choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice: Option<(u64, PageChoice)>,
    /// Wrong passwords at this machine.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tries: Vec<PageTry>,
    /// The newest sign-ins on all machines, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sign_ins: Vec<SignIn>,
    /// Those of them that the Human knows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<PhoneId>,
}

/// What came from one address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageTry {
    pub from: IpAddr,
    /// It is a device of the Human's tailnet user.
    pub own: bool,
    /// Wrong ones since the last right one.
    pub wrong: u32,
    /// When the last of them was, in Unix milliseconds.
    pub at: u64,
    /// When there was a right one. What was before it does not count, on any machine.
    pub right: u64,
}

/// A device that signed in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SignIn {
    /// In Unix milliseconds.
    pub at: u64,
    pub device: PhoneId,
    pub name: Label,
    pub from: IpAddr,
    /// Where the password was typed.
    pub machine: Label,
}

/// The page as this machine sees it, for screens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageInfo {
    /// The Human wants a page.
    pub on: bool,
    /// Who serves it now. `None` while no machine does.
    pub machine: Option<Label>,
    pub is_here: bool,
    /// Since when, in Unix milliseconds.
    pub since: Option<u64>,
    /// The machine that the Human chose. `None`: murmur picks.
    pub picked: Option<Label>,
    /// All machines of the Human, this one first.
    pub machines: Vec<PageMachine>,
    /// Sign-ins that the Human said nothing about yet, newest first.
    pub new: Vec<SignIn>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageMachine {
    pub name: Label,
    pub is_this: bool,
    pub online: bool,
    /// Where it answers. `None` if it never said.
    pub url: Option<String>,
    /// Its page could start.
    pub able: bool,
    /// The Human does not want the page there.
    pub never: bool,
}

impl PageInfo {
    /// Why no machine serves the page now, in words for the Human. `None` if one does, or
    /// if the page is off.
    pub fn nobody(&self) -> Option<&'static str> {
        if !self.on || self.machine.is_some() {
            return None;
        }
        let mut may = self.machines.iter().filter(|one| one.online && !one.never);
        Some(match may.next() {
            None => "No machine that may serve the page is on.",
            Some(_) if may.all(|one| !one.able) && self.machines.iter().all(|one| !one.able) => {
                "The page cannot start on any machine."
            }
            Some(_) => "A machine takes the page over now. This takes some seconds.",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(name: &str, online: bool, never: bool, able: bool) -> PageMachine {
        PageMachine {
            name: name.parse().unwrap(),
            is_this: false,
            online,
            url: None,
            able,
            never,
        }
    }

    #[test]
    fn it_says_why_there_is_no_page() {
        let info = |machines| PageInfo {
            on: true,
            machines,
            ..PageInfo::default()
        };
        let nobody = |machines| info(machines).nobody().unwrap_or_default();
        assert!(nobody(vec![machine("desk", false, false, true)]).starts_with("No machine"));
        assert!(nobody(vec![machine("desk", true, true, true)]).starts_with("No machine"));
        assert!(nobody(vec![machine("desk", true, false, false)]).contains("cannot start"));
        assert!(nobody(vec![machine("desk", true, false, true)]).contains("takes the page"));
        let off = PageInfo::default();
        assert_eq!(off.nobody(), None);
        let served = PageInfo {
            machine: Some("desk".parse().unwrap()),
            ..info(Vec::new())
        };
        assert_eq!(served.nobody(), None);
    }

    #[test]
    fn facts_say_only_what_there_is() {
        let json = serde_json::to_string(&PageFacts::default()).unwrap();
        assert_eq!(json, "{}");
        let later = r#"{"choice":null,"more":1}"#;
        let facts: PageFacts = serde_json::from_str(later).unwrap();
        assert_eq!(facts, PageFacts::default());
    }
}
