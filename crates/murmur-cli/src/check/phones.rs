//! Why a phone does or does not reach the web page, as the daemon of this
//! machine tells it. The window and the page say the same.

use murmur_proto::{ReachLine, ReachTone, Status};

use super::{Check, Host, Level};
use crate::look::Look;

const PHONE: &str = "Phone";
const PAGE: &str = "Web page";
const LOST: &str = "it cannot open the page";

/// What the daemon found, in its words. Empty if it did not look yet.
fn reach_lines(status: &Status, look: &Look) -> Vec<ReachLine> {
    status.reach_lines(|at| look.since(at))
}

/// `shields_up` is `None` if Tailscale does not say.
pub fn phones(status: &Status, shields_up: Option<bool>, host: &Host, look: &Look) -> Vec<Check> {
    let mut checks = Vec::new();
    if shields_up == Some(true) && status.web.is_some() {
        checks.push(Check::bad(
            "Incoming",
            "tailnet.shields_up",
            "Tailscale blocks all incoming connections, also from phones",
            host.allow_incoming(),
        ));
    }
    checks.extend(reach_lines(status, look).into_iter().map(check));
    checks
}

fn check(line: ReachLine) -> Check {
    let name = match line.code {
        Some("web.page_silent" | "web.page_closed") => PAGE,
        None if line.text.starts_with("This machine") => PAGE,
        _ => PHONE,
    };
    // The advice to stay connected is a part of the way out.
    let fix = match (line.fix, line.keep) {
        (Some(fix), Some(keep)) => Some(format!("{fix} {keep}")),
        (fix, keep) => fix.or(keep.map(str::to_owned)),
    };
    let basis = Check::ok(name, false, line.text);
    match line.tone {
        ReachTone::Good => basis,
        ReachTone::Plain => Check {
            level: Level::Warning,
            fix,
            code: line.code,
            ..basis
        },
        ReachTone::Warn => Check {
            level: Level::Warning,
            lost: Some(LOST.into()),
            fix,
            code: line.code,
            ..basis
        },
        ReachTone::Bad => Check {
            level: Level::Problem,
            required: true,
            lost: Some("no phone can open the page".into()),
            fix,
            code: line.code,
            ..basis
        },
    }
}

/// For `murmur doctor`. A phone that is away is no fault of this machine, so it is told and not
/// counted. A page that no phone can reach is one.
pub fn web(status: &Status, host: &Host, look: &Look) -> Vec<Check> {
    let lines = reach_lines(status, look);
    let away = lines
        .iter()
        .find(|line| line.code == Some("web.phone_offline"));
    let more = away.map_or_else(String::new, |line| {
        let first = line.text.split(',').next().unwrap_or_default();
        format!("; {first}: `murmur web` says what to do")
    });
    let found = if status.web.is_some() {
        "on; if a phone cannot open it, `murmur web` says why"
    } else if status.roles.page_url.is_some() {
        "on another machine, since only the main one serves it"
    } else {
        "off; `murmur web pair` turns it on and connects a phone"
    };
    let mut checks = vec![Check::ok("Web page", false, format!("{found}{more}"))];
    let all = phones(status, None, host, look);
    checks.extend(
        all.into_iter()
            .filter(|check| check.level == Level::Problem),
    );
    checks
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use murmur_proto::{NearPhone, PageReach, PhoneState, PhoneSystem, Reach};

    use super::*;

    /// `doctor` counts a page that nobody can reach, and only names a phone
    /// that is away.
    #[test]
    fn doctor_counts_a_silent_page_and_only_names_a_phone() {
        let mut status = Status::default();
        status.roles.page_url = Some("http://100.64.0.2:47801/".into());
        let pocket = NearPhone {
            name: "pocket".into(),
            system: PhoneSystem::Ios,
            state: PhoneState::Away,
            since: None,
        };
        status.reach = Some(Reach {
            phones: Some(vec![pocket]),
            page: Some(PageReach::Silent),
            at: 1,
        });
        let host = Host::new("linux", "x86_64", "ID=arch", false);
        let look = Look {
            color: false,
            shades: false,
            width: None,
            now: 0,
            zone: jiff::tz::TimeZone::UTC,
        };
        let checks = web(&status, &host, &look);
        let [page, silent] = &checks[..] else {
            panic!("two checks: {checks:?}");
        };
        assert_eq!(page.level, Level::Ok);
        assert_eq!(
            page.found,
            "on another machine, since only the main one serves it; pocket is not connected to \
             your tailnet: `murmur web` says what to do"
        );
        assert_eq!(silent.level, Level::Problem);
        assert_eq!(silent.code, Some("web.page_silent"));
        assert!(silent.fix.as_deref().unwrap().contains("TCP port 47801"));

        status.reach = None;
        let quiet = web(&status, &host, &look);
        assert_eq!(quiet.len(), 1, "an older daemon says nothing: {quiet:?}");
    }
}
