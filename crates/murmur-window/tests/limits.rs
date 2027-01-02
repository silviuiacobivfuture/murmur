//! Limits of agents, rules that end by themselves and what agents used, in the window. The
//! page does the same in `murmur-web/tests/limits.mjs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_core::Policy;
use murmur_proto::{
    ApprovalOf, Change, ChangeAsk, Ends, LimitAsk, LimitKind, LimitOf, Request, RoomAsk, WorkLimits,
};
use support::{
    board, data,
    look::{SIZE, last, shows},
    managed,
    stage::Stage,
};

const PHONE: (f32, f32) = (390.0, 8_000.0);
const TALL: (f32, f32) = (1280.0, 6_000.0);

fn at_a_limit(size: (f32, f32)) -> Stage {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    board::bounds::play(&mut state.status, data::now());
    Stage::new(Some(state), size)
}

fn limits(stage: &Stage) -> Vec<LimitAsk> {
    let all = stage.seen().into_iter().filter_map(|one| match one {
        Request::Limits(ask) if ask != LimitAsk::Used => Some(ask),
        _ => None,
    });
    all.collect()
}

#[test]
fn a_card_says_what_stopped_and_lets_it_go_on_once() {
    for size in [TALL, PHONE] {
        let mut stage = at_a_limit(size);
        stage.view("Inbox");
        // A phone shows one card after the other.
        while size == PHONE && !stage.shows("It reached its limit") {
            stage.click("Next");
        }
        stage.wait_for("It reached its limit of 60 minutes of work.");
        shows(
            &stage,
            &[
                "Nothing was ended.",
                "2 messages wait for it.",
                "Go on once: The count",
            ],
        );
        stage.reach("Go on once");
        stage.wait_until_gone("It reached its limit");
        assert!(matches!(
            limits(&stage).as_slice(),
            [LimitAsk::GoOn {
                limit: LimitKind::Minutes,
                ..
            }]
        ));
    }
}

#[test]
fn the_card_leads_to_the_limit_that_counts() {
    let mut stage = at_a_limit(TALL);
    stage.view("Inbox");
    stage.reach("Change the limit");
    stage.wait_for("Limits for each agent of this room");
    shows(&stage, &["Only you can set limits, never an agent."]);
    // The first field has the focus, which is for agents at once.
    stage.write("3");
    stage.key(Key::Enter);
    let set = WorkLimits {
        at_once: Some(3),
        minutes: Some(60),
        ..WorkLimits::default()
    };
    let of = LimitOf::Room;
    assert_eq!(limits(&stage), [LimitAsk::Set { of, limits: set }]);
}

#[test]
fn a_number_that_cannot_be_used_is_not_sent() {
    let mut stage = at_a_limit(TALL);
    stage.view("Inbox");
    stage.reach("Change the limit");
    stage.write("soon");
    stage.wait_for("Write a number from 1 to 100, or off");
    stage.key(Key::Enter);
    assert_eq!(limits(&stage), []);
}

#[test]
fn a_rule_says_that_it_ends_and_can_stay() {
    let mut stage = at_a_limit(TALL);
    stage.view("Inbox");
    stage.wait_for("A rule ends soon");
    stage.reach("Keep it");
    stage.settle();
    assert!(stage.seen().into_iter().any(|one| matches!(
        one,
        Request::Change(ChangeAsk::Preview {
            change: Change::Approval {
                of: ApprovalOf::Room,
                policy: Some(Policy::Auto)
            }
        })
    )));
    let mut stage = at_a_limit(TALL);
    stage.view("Inbox");
    stage.reach("Let it end");
    stage.wait_until_gone("A rule ends soon");
    assert!(matches!(limits(&stage).as_slice(), [LimitAsk::Seen { .. }]));
}

#[test]
fn a_rule_gets_an_end_before_anything_is_asked() {
    let mut stage = at_a_limit(TALL);
    stage.room("home");
    stage.reach("Set a rule that ends by itself for each agent of this room");
    stage.wait_for("A rule that ends by itself");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("90m");
    stage.reach("Go on");
    stage.settle();
    let Some(Request::Change(ChangeAsk::Preview { change })) = last(&stage) else {
        panic!("nothing was asked");
    };
    let Change::Timed {
        of, policy, ends, ..
    } = change
    else {
        panic!("{change:?}");
    };
    assert_eq!((of, policy), (ApprovalOf::Room, Policy::Auto));
    assert_eq!(ends, Ends::After { minutes: 90 });
}

#[test]
fn money_is_always_called_an_estimate() {
    let mut stage = at_a_limit(TALL);
    stage.room("home");
    stage.reach("Usage");
    stage.wait_for("50 k of 200 k, 25 percent");
    shows(
        &stage,
        &[
            "1 turn without a number.",
            "Estimate of Claude Code: about $1.23.",
            "On a plan you do not pay this amount.",
        ],
    );
}

#[test]
fn a_new_room_begins_with_a_template() {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Rooms");
    stage.click("New room");
    stage.wait_for("Name of the room");
    stage.write("garden");
    // The first room of this Human needs a password.
    for name in ["New murmur password", "The same again"] {
        stage.click(name);
        stage.write("a long password");
    }
    stage.pick("Template: No template", "build");
    stage.reach("Create");
    stage.settle();
    let begins = stage.seen().into_iter().any(|one| {
        matches!(one, Request::Room(RoomAsk::BeginWith { template }) if template.name.as_str() == "build")
    });
    assert!(begins);
}
