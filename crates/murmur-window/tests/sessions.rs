//! Several sessions, and several Humans in one.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::{Request, Sender};
use support::{
    data,
    people::{HOME, OFFICE, invitation, shared},
    stage::Stage,
};

const LARGE: (f32, f32) = (1120.0, 740.0);
const TALL: (f32, f32) = (1120.0, 3600.0);

fn choose(stage: &mut Stage, menu: &str, name: &str) {
    stage.click(menu);
    // The list in the settings has the names as well, without a mark before.
    let item = format!("  {name}");
    let item = stage.window.get_by_label_contains(&item);
    item.click();
    stage.settle();
}

fn to_office(stage: &mut Stage) {
    choose(stage, "Choose a session, 1 waiting in others", "office");
    stage.wait_for("of ann, not yours");
}

/// What was asked in one of the sessions, without opening pictures and such.
fn seen(stage: &Stage, id: &str) -> Vec<Request> {
    let daemon = stage.daemon.as_ref().unwrap();
    let mut state = daemon.state.lock().unwrap();
    let mut seen = state.at(&Some(id.into())).seen.clone();
    seen.retain(|request| {
        !matches!(
            request,
            Request::Storage | Request::Nets | Request::Preview { .. }
        )
    });
    seen
}

#[test]
fn what_is_done_after_switching_happens_in_the_other_session() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    assert!(!stage.shows("not yours"));
    to_office(&mut stage);
    assert!(stage.shows("Monthly reports") && !stage.shows("Code reviewer"));
    stage.ctrl(Key::Num6);
    stage.key(Key::A);
    stage.settle();
    let decided = |request: &Request| matches!(request, Request::Decide { allow: true, .. });
    assert!(seen(&stage, OFFICE).iter().any(decided));
    assert!(!seen(&stage, HOME).iter().any(decided));
}

#[test]
fn drafts_stay_with_their_session_and_are_not_lost_when_closing() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    stage.ctrl(Key::Num2);
    stage.write("Half a thought for home");
    to_office(&mut stage);
    assert!(!stage.holds("Half a thought"));
    stage.window.key_press(Key::Escape);
    stage.window.step();
    assert!(!stage.wishes.lock().unwrap().close);
    stage.settle();
    assert!(stage.shows("1 message that is not sent yet"));
    stage.click("Cancel");
    choose(&mut stage, "Choose a session, 2 waiting in others", "home");
    stage.wait_for("Connected");
    assert!(stage.holds("Half a thought for home"));
    stage.key(Key::Enter);
    stage.settle();
    let sent = |request: &Request| matches!(request, Request::Send { from: Sender::User, text, .. } if text.contains("Half"));
    assert!(seen(&stage, HOME).iter().any(sent));
}

#[test]
fn a_session_that_is_gone_gives_way_to_the_usual_one() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    let state = stage.daemon.take().unwrap().state.clone();
    stage.wait_for("Disconnected");
    {
        let mut state = state.lock().unwrap();
        state.elsewhere.clear();
        state.status.sessions.truncate(1);
    }
    stage.daemon = Some(support::Fake::share(stage.socket(), state));
    stage.wait_for("office is not on this machine any more");
    stage.wait_for("Code reviewer");
    assert!(!stage.shows("not yours"));
}

#[test]
fn a_small_window_says_whose_session_it_is() {
    let mut stage = Stage::new(Some(shared()), (460.0, 620.0));
    to_office(&mut stage);
    assert!(stage.shows("office of ann, not yours"));
    for key in [Key::Num2, Key::Num6, Key::Num7] {
        stage.ctrl(key);
        assert!(stage.shows("office of ann, not yours"));
    }
}

#[test]
fn others_are_named_and_only_their_own_human_controls_their_machines() {
    let mut stage = Stage::new(Some(shared()), TALL);
    assert!(stage.shows("frontend@laptop of bob"));
    stage.ctrl(Key::Num2);
    stage.click("Code reviewer, reviewer@desk");
    assert!(stage.shows("Hello, bob here") && stage.shows("bob"));
    stage.ctrl(Key::Num7);
    stage.settle();
    assert!(stage.shows("Only bob decides about policies"));
    assert!(stage.shows("Receive policy for desk"));
    for gone in [
        "Receive policy for laptop",
        "Remove frontend@laptop from the session",
        "Make frontend@laptop the orchestrator",
    ] {
        assert!(!stage.shows(gone), "{gone}");
    }
    assert!(stage.shows("Make reviewer@desk the orchestrator"));

    to_office(&mut stage);
    assert!(stage.shows("This session belongs to ann"));
    assert!(!stage.shows("Make reports@desk the orchestrator"));
    assert!(!stage.shows("Invite somebody"));
}

#[test]
fn inviting_asks_for_names_and_password_and_shows_the_code_once() {
    let mut state = shared();
    state.status.humans[0].name = None;
    let mut stage = Stage::new(Some(state), TALL);
    stage.ctrl(Key::Num7);
    stage.click("Invite somebody");
    assert!(stage.shows("Share a session only with people you trust"));
    stage.write("carol");
    stage.key(Key::Tab);
    stage.write("dan");
    stage.key(Key::Tab);
    stage.write("a guess");
    stage.key(Key::Enter);
    stage.settle();
    assert!(stage.shows("that is not the password [pair.rejected]"));
    stage.window.get_by_label("Session password").focus();
    stage.settle();
    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.settle();
    assert!(stage.shows("Invitation for carol"));
    stage.click("Copy the invitation");
    let copied = stage.wishes.lock().unwrap().copied.clone();
    assert_eq!(copied, [invitation().code().0]);
    let invites = seen(&stage, HOME)
        .into_iter()
        .filter_map(|request| match request {
            Request::Invite { human, owner, .. } => Some((human, owner)),
            _ => None,
        });
    let expected = (Some("carol".parse().unwrap()), Some("dan".parse().unwrap()));
    assert_eq!(invites.collect::<Vec<_>>(), [expected.clone(), expected]);
    stage.key(Key::Escape);
    assert!(!stage.shows(&invitation().code().0));
}

#[test]
fn an_invitation_leads_into_the_session_it_is_for() {
    let mut state = shared();
    state.status.sessions.truncate(1);
    let mut stage = Stage::new(Some(state), TALL);
    stage.ctrl(Key::Num7);
    stage.click("Accept an invitation");
    stage.write("not a code");
    stage.key(Key::Enter);
    assert!(stage.shows("This is not a whole invitation"));
    assert!(seen(&stage, HOME).is_empty());
    stage.key(Key::Escape);
    stage.click("Accept an invitation");
    stage.write(&invitation().code().0);
    stage.key(Key::Enter);
    stage.wait_for("of ann, not yours");
    assert!(stage.shows("This machine is in the session office now"));
    assert!(seen(&stage, HOME).iter().any(|request| matches!(request,
        Request::AcceptInvitation { machine, another: true, .. } if machine.as_str() == "desk")));
}

#[test]
fn a_guest_needs_a_pin_to_invite_a_machine() {
    let mut state = shared();
    state.elsewhere[0].1.pin = Some("4711".into());
    state.elsewhere[0].1.status.pin_set = true;
    let mut stage = Stage::new(Some(state), TALL);
    to_office(&mut stage);
    stage.ctrl(Key::Num7);
    stage.click("Invite another machine of yours");
    assert!(stage.shows("Unlock") && !stage.shows("Create invitation"));
    stage.write("4711");
    stage.key(Key::Enter);
    stage.settle();
    stage.click("Create invitation");
    assert!(stage.shows("Invitation for your other machine"));
    let asked = |request: &Request| matches!(request, Request::Invite { human: None, .. });
    assert!(seen(&stage, OFFICE).iter().any(asked));
}

#[test]
fn humans_and_invitations_can_be_taken_away() {
    let mut stage = Stage::new(Some(shared()), TALL);
    stage.ctrl(Key::Num7);
    stage.click("Cancel the invitation for carol");
    stage.click("Remove bob from the session");
    stage.click("Remove from session");
    let expected = [
        Request::CancelInvitation {
            human: Some("carol".parse().unwrap()),
        },
        Request::RemoveHuman {
            human: "bob".parse().unwrap(),
        },
    ];
    assert_eq!(seen(&stage, HOME), expected);
}

#[test]
fn the_window_opens_again_where_it_was_left() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    stage.ctrl(Key::Num7);
    assert!(stage.shows("Receive policy"));
    stage.reopen();
    stage.wait_for("of ann, not yours");
    assert!(stage.shows("Receive policy"));
}

#[test]
fn a_session_that_ended_meanwhile_is_no_problem() {
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.state.lock().unwrap().elsewhere.clear();
    stage.reopen();
    stage.wait_for("Code reviewer");
    assert!(!stage.shows("is not on this machine any more"));
}

#[test]
fn a_new_team_says_how_agents_of_others_get_into_it() {
    let mut state = shared();
    for machine in &mut state.status.machines {
        if machine.is_foreign {
            machine.agents.clear();
        }
    }
    let mut stage = Stage::new(Some(state), LARGE);
    stage.ctrl(Key::Num5);
    stage.click("New team");
    assert!(stage.shows("is in this session yet"));
    assert!(stage.shows("types /murmur in"));
    let mut stage = Stage::new(Some(shared()), LARGE);
    to_office(&mut stage);
    stage.ctrl(Key::Num5);
    stage.click("New team");
    assert!(stage.shows("The owner of this session decides about agents of others"));
}
