//! A phone outside the tailnet shows only a blank page. The window says before
//! whether a phone can open the page, in the settings and above the picture of the address.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use murmur_proto::{Activity, NearPhone, PageReach, PhoneState, PhoneSystem, Reach};
use support::{
    State, data,
    look::{SIZE, hides, shows},
    stage::Stage,
};

const HOUR: u64 = 3_600_000;

fn pocket(state: PhoneState, since: Option<u64>) -> Option<Vec<NearPhone>> {
    Some(vec![NearPhone {
        name: "pocket".into(),
        system: PhoneSystem::Ios,
        state,
        since,
    }])
}

fn with(phones: Option<Vec<NearPhone>>, page: Option<PageReach>) -> State {
    let mut state = data::busy();
    state.status.web = Some("http://100.64.0.1:47801/".into());
    state.status.reach = Some(Reach {
        phones,
        page,
        at: data::now(),
    });
    state
}

fn settings(state: State) -> Stage {
    let mut stage = Stage::new(Some(state), SIZE);
    stage.setting("Access");
    stage
}

#[test]
fn a_phone_that_is_away_is_told_before_it_tries_and_the_line_follows_the_phone() {
    let since = data::now() - 9 * HOUR;
    let mut stage = settings(with(pocket(PhoneState::Away, Some(since)), None));
    let away = "pocket is not connected to your tailnet, so the page cannot open on it. It was \
                connected 9 h ago.";
    let back = "Open the Tailscale app on it and switch it on. Then load the page again.";
    let keep = "So that it stays connected: in the Tailscale app, tap your picture and turn on \
                VPN On Demand.";
    shows(&stage, &[away, back, keep]);
    hides(&stage, &["Checked", "run `murmur web` in a terminal"]);

    stage.reach("Open the page on a phone");
    shows(&stage, &["http://100.64.0.1:47801/", "Copy address"]);
    shows(&stage, &["Scan this with the phone's camera.", away, back]);

    // The Human opens the Tailscale app. Nobody has to ask again.
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        state.status.reach = with(pocket(PhoneState::Idle, None), None).status.reach;
    });
    daemon.tell(Activity::StatusChanged);
    stage.wait_for("pocket is connected to your tailnet. It has not opened the page yet.");
    hides(&stage, &[away, keep]);
}

#[test]
fn no_phone_an_unknown_tailnet_and_an_older_daemon_differ() {
    let stage = settings(with(Some(Vec::new()), None));
    shows(
        &stage,
        &[
            "No phone of yours is in the tailnet.",
            "Install the Tailscale app on the phone and sign in with the same user as on this \
             machine.",
        ],
    );
    let stage = settings(with(None, None));
    shows(&stage, &["murmur cannot tell if your phone is connected."]);
    hides(&stage, &["No phone of yours"]);
    let mut old = with(None, None);
    old.status.reach = None;
    let stage = settings(old);
    shows(&stage, &["No other device has opened it yet."]);
    hides(&stage, &["murmur cannot tell", "No phone of yours"]);
}

#[test]
fn what_is_old_is_marked_and_a_phone_that_never_came_gets_no_advice_to_stay() {
    let mut state = with(pocket(PhoneState::Away, None), None);
    state.status.reach.as_mut().unwrap().at = data::now() - 2 * HOUR;
    let stage = settings(state);
    shows(
        &stage,
        &[
            "pocket is not connected to your tailnet, so the page cannot open on it.",
            "Checked 2 h ago",
        ],
    );
    hides(&stage, &["So that it stays connected", "It was connected"]);
}

/// The Human sits at a machine that does not serve the page.
#[test]
fn a_machine_without_the_page_says_whether_the_page_answers() {
    let mut state = with(pocket(PhoneState::Connected, None), Some(PageReach::Silent));
    let status = &mut state.status;
    status.web = None;
    status.roles.page_url = Some("http://100.64.0.2:47801/".into());
    let stage = settings(state);
    shows(
        &stage,
        &[
            "This machine gets no answer from the page on",
            "its firewall lets in TCP port 47801 from the tailnet.",
            "pocket is connected to your tailnet. The page can open on it.",
        ],
    );
}
