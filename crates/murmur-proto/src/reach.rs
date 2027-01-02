//! Whether a phone of the Human can open the page now, and the words for it.
//!
//! A machine learns this from its own Tailscale client and tells only its own
//! screens. It is never sent to another machine, so no Guest of a room sees it.
//! The page says the same in `page/sheets/reach.js`.

use serde::{Deserialize, Serialize};

use crate::{MachineInfo, Status};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reach {
    /// The Human's own phones and tablets in the tailnet. `None` if the tailnet
    /// does not say which devices are theirs.
    pub phones: Option<Vec<NearPhone>>,
    /// What this machine got from the page on another one. `None` if the page is
    /// here, or nobody tried yet.
    pub page: Option<PageReach>,
    /// When this machine asked its tailnet, in Unix milliseconds.
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NearPhone {
    /// As the tailnet calls it. Show it as text.
    pub name: String,
    pub system: PhoneSystem,
    pub state: PhoneState,
    /// When it opened the page, or when the tailnet last heard of it if it is
    /// away. Unix milliseconds.
    #[serde(default)]
    pub since: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneSystem {
    Ios,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneState {
    /// It got an answer from the page of this machine.
    Opened,
    /// In the tailnet, and the page of this machine has not seen it.
    Idle,
    /// In the tailnet. The page is on another machine, which knows the rest.
    Connected,
    /// Not in the tailnet now, so no address of the page works on it.
    Away,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageReach {
    Answers,
    /// No answer at all: that machine is off, or a firewall drops the port.
    Silent,
    /// That machine answers, but nothing listens on the port.
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReachTone {
    Good,
    Plain,
    Warn,
    Bad,
}

/// One thing to tell the Human, the same in the terminal, the window and the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReachLine {
    pub tone: ReachTone,
    pub text: String,
    pub fix: Option<String>,
    /// How it stays so. Optional for the Human.
    pub keep: Option<&'static str>,
    /// For `murmur explain`.
    pub code: Option<&'static str>,
}

pub const NO_PHONE: &str = "No phone of yours is in the tailnet.";
pub const NO_PHONE_FIX: &str =
    "Install the Tailscale app on the phone and sign in with the same user as on this machine.";
pub const CANNOT_TELL: &str = "murmur cannot tell if your phone is connected. The tailnet does not \
                               say which devices are yours.";
pub const CANNOT_TELL_FIX: &str =
    "The phone needs the Tailscale app, switched on, in the same tailnet as this machine.";
pub const AWAY_FIX: &str =
    "Open the Tailscale app on it and switch it on. Then load the page again.";
pub const IDLE_FIX: &str = "Open the address on it. If it does not load, switch Tailscale off and \
                            on again on the phone.";
pub const KEEP_IOS: &str = "So that it stays connected: in the Tailscale app, tap your picture and \
                            turn on VPN On Demand.";
pub const KEEP_ANDROID: &str = "So that it stays connected: in the settings of Android, turn on \
                                Always-on VPN for Tailscale.";

impl Status {
    /// The machine that serves the page, if it is not this one.
    pub fn page_machine(&self) -> Option<&MachineInfo> {
        if let Some(name) = self
            .roles
            .page
            .as_ref()
            .and_then(|page| page.machine.as_ref())
        {
            let mut machines = self.machines.iter();
            return machines.find(|machine| !machine.is_this && machine.name == *name);
        }
        let url = self
            .roles
            .page_url
            .as_ref()
            .filter(|_| self.web.is_none())?;
        let serves = |machine: &&MachineInfo| {
            let roles = machine
                .facts
                .as_ref()
                .and_then(|facts| facts.roles.as_ref());
            !machine.is_this && roles.is_some_and(|roles| roles.page_url.as_ref() == Some(url))
        };
        self.machines.iter().find(serves)
    }

    /// The machine that serves the page now, also if it is this one.
    pub fn page_holder(&self) -> Option<&MachineInfo> {
        let here = self.web.is_some() && self.roles.page.as_ref().is_none_or(|page| page.is_here);
        match here {
            true => self.machines.iter().find(|machine| machine.is_this),
            false => self.page_machine(),
        }
    }

    /// What to tell about the phones. Empty if this machine did not look yet.
    pub fn reach_lines(&self, ago: impl Fn(u64) -> String) -> Vec<ReachLine> {
        let machine = self.page_machine().map(|machine| machine.name.as_str());
        let reach = self.reach.as_ref();
        reach.map_or_else(Vec::new, |reach| reach.lines(machine, ago))
    }
}

impl Reach {
    /// `ago` words a time that has passed, such as "9 h". `machine` is where the
    /// page is, if not here.
    pub fn lines(&self, machine: Option<&str>, ago: impl Fn(u64) -> String) -> Vec<ReachLine> {
        let line = |tone, text: String, fix: Option<String>, code| ReachLine {
            tone,
            text,
            fix,
            keep: None,
            code,
        };
        let there = machine.unwrap_or("the other machine");
        let mut lines = Vec::new();
        match self.page {
            Some(PageReach::Silent) => lines.push(line(
                ReachTone::Bad,
                format!("This machine gets no answer from the page on {there}."),
                Some(format!(
                    "Make sure that {there} is on, and that its firewall lets in TCP port 47801 \
                     from the tailnet."
                )),
                Some("web.page_silent"),
            )),
            Some(PageReach::Closed) => lines.push(line(
                ReachTone::Bad,
                format!("The page does not run on {there} at the moment."),
                Some(format!("Run `murmur fix` on {there}.")),
                Some("web.page_closed"),
            )),
            Some(PageReach::Answers) => lines.push(line(
                ReachTone::Good,
                format!("This machine can open the page on {there} over the tailnet."),
                None,
                None,
            )),
            None => {}
        }
        let Some(phones) = &self.phones else {
            let fix = Some(CANNOT_TELL_FIX.into());
            lines.push(line(
                ReachTone::Plain,
                CANNOT_TELL.into(),
                fix,
                Some("web.phone_unknown"),
            ));
            return lines;
        };
        if phones.is_empty() {
            let fix = Some(NO_PHONE_FIX.into());
            lines.push(line(
                ReachTone::Warn,
                NO_PHONE.into(),
                fix,
                Some("web.no_phone"),
            ));
        }
        lines.extend(phones.iter().map(|phone| phone.line(&ago)));
        lines
    }
}

impl NearPhone {
    fn line(&self, ago: &impl Fn(u64) -> String) -> ReachLine {
        let name = &self.name;
        let since = self.since.map(ago);
        let (tone, text, fix, code) = match (self.state, since) {
            (PhoneState::Opened, Some(since)) => {
                let text = format!("{name} opened the page {since} ago.");
                (ReachTone::Good, text, None, None)
            }
            (PhoneState::Opened, None) => (
                ReachTone::Good,
                format!("{name} opened the page."),
                None,
                None,
            ),
            (PhoneState::Idle, _) => (
                ReachTone::Plain,
                format!("{name} is connected to your tailnet. It has not opened the page yet."),
                Some(IDLE_FIX.to_owned()),
                Some("web.not_reached"),
            ),
            (PhoneState::Connected, _) => (
                ReachTone::Good,
                format!("{name} is connected to your tailnet. The page can open on it."),
                None,
                None,
            ),
            (PhoneState::Away, since) => {
                let seen = since.map_or_else(String::new, |since| {
                    format!(" It was connected {since} ago.")
                });
                (
                    ReachTone::Warn,
                    format!(
                        "{name} is not connected to your tailnet, so the page cannot open on \
                         it.{seen}"
                    ),
                    Some(AWAY_FIX.to_owned()),
                    Some("web.phone_offline"),
                )
            }
        };
        // Only for a phone that was connected before: it knows the app already.
        let was_there = self.state == PhoneState::Away && self.since.is_some();
        let keep = was_there.then_some(match self.system {
            PhoneSystem::Ios => KEEP_IOS,
            PhoneSystem::Android => KEEP_ANDROID,
        });
        ReachLine {
            tone,
            text,
            fix,
            keep,
            code,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn phone(state: PhoneState, since: Option<u64>) -> NearPhone {
        NearPhone {
            name: "pocket".into(),
            system: PhoneSystem::Ios,
            state,
            since,
        }
    }

    fn told(reach: &Reach) -> Vec<ReachLine> {
        reach.lines(Some("desk"), |at| format!("<{at}>"))
    }

    #[test]
    fn a_phone_that_is_away_is_told_how_to_come_back_and_how_to_stay() {
        let reach = Reach {
            phones: Some(vec![phone(PhoneState::Away, Some(7))]),
            page: None,
            ..Reach::default()
        };
        let [line] = &told(&reach)[..] else {
            panic!("one line")
        };
        assert_eq!(line.tone, ReachTone::Warn);
        assert_eq!(
            line.text,
            "pocket is not connected to your tailnet, so the page cannot open on it. It was \
             connected <7> ago."
        );
        assert_eq!(line.fix.as_deref(), Some(AWAY_FIX));
        assert_eq!(line.keep, Some(KEEP_IOS));
        assert_eq!(line.code, Some("web.phone_offline"));
    }

    #[test]
    fn a_phone_that_never_connected_gets_no_advice_to_stay() {
        let mut never = phone(PhoneState::Away, None);
        never.system = PhoneSystem::Android;
        let reach = Reach {
            phones: Some(vec![never.clone()]),
            page: None,
            ..Reach::default()
        };
        let line = &told(&reach)[0];
        assert_eq!(line.keep, None);
        assert_eq!(
            line.text,
            "pocket is not connected to your tailnet, so the page cannot open on it."
        );
        never.since = Some(1);
        let reach = Reach {
            phones: Some(vec![never]),
            page: None,
            ..Reach::default()
        };
        assert_eq!(told(&reach)[0].keep, Some(KEEP_ANDROID));
    }

    #[test]
    fn connected_phones_are_good_and_an_idle_one_gets_a_hint() {
        let phones = vec![
            phone(PhoneState::Opened, Some(3)),
            phone(PhoneState::Idle, None),
            phone(PhoneState::Connected, None),
        ];
        let reach = Reach {
            phones: Some(phones),
            page: None,
            ..Reach::default()
        };
        let lines = told(&reach);
        assert_eq!(lines[0].text, "pocket opened the page <3> ago.");
        assert_eq!((lines[0].tone, &lines[0].fix), (ReachTone::Good, &None));
        assert_eq!(lines[1].fix.as_deref(), Some(IDLE_FIX));
        assert_eq!(lines[1].tone, ReachTone::Plain);
        assert_eq!(lines[2].tone, ReachTone::Good);
        assert!(lines.iter().all(|line| line.keep.is_none()));
    }

    #[test]
    fn no_phone_and_an_unknown_tailnet_differ() {
        let none = Reach {
            phones: Some(Vec::new()),
            page: None,
            ..Reach::default()
        };
        assert_eq!(told(&none)[0].text, NO_PHONE);
        assert_eq!(told(&none)[0].fix.as_deref(), Some(NO_PHONE_FIX));
        let unknown = told(&Reach::default());
        assert_eq!(unknown[0].text, CANNOT_TELL);
        assert_eq!(unknown[0].tone, ReachTone::Plain);
        assert_eq!(unknown.len(), 1);
    }

    #[test]
    fn a_page_that_does_not_answer_comes_first() {
        let reach = Reach {
            phones: Some(vec![phone(PhoneState::Connected, None)]),
            page: Some(PageReach::Silent),
            ..Reach::default()
        };
        let lines = told(&reach);
        assert_eq!(lines[0].tone, ReachTone::Bad);
        assert_eq!(
            lines[0].text,
            "This machine gets no answer from the page on desk."
        );
        assert!(lines[0].fix.as_deref().unwrap().contains("TCP port 47801"));
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn an_older_daemon_sends_nothing_and_a_newer_one_more() {
        let reach: Reach = serde_json::from_str(r#"{"future":1}"#).unwrap();
        assert_eq!(reach, Reach::default());
        let json = serde_json::to_string(&phone(PhoneState::Away, None)).unwrap();
        assert!(json.contains(r#""system":"ios""#) && json.contains(r#""state":"away""#));
    }
}
