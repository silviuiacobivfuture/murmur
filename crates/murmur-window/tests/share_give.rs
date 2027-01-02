//! How an owner shares a room, sees what was done and ends the access.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{Danger, Request, ShareAsk, ShareLevel};
use support::{
    State, data,
    look::{SIZE, enabled, hides, seen_in, shows},
    people::HOME,
    shares::owner,
    stage::Stage,
};

const HOUR: u64 = 3_600_000;
const GIVE: &str = "Give bob full access for 8 hours";

fn stage(state: State) -> Stage {
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Inbox");
    stage
}

fn people(stage: &mut Stage) {
    stage.view("Rooms");
    stage.reach("Open home, ");
    stage.reach("Open People: ");
}

fn given(stage: &Stage) -> Vec<ShareAsk> {
    let asks = seen_in(stage, HOME).into_iter();
    let asks = asks.filter_map(|request| match request {
        Request::Share(ask) => Some(ask),
        _ => None,
    });
    asks.collect()
}

#[test]
fn access_is_given_in_four_steps_with_the_name_and_the_password() {
    let mut stage = stage(owner(None));
    people(&mut stage);
    shows(&stage, &["Own agents only"]);
    stage.reach("Share this room");
    shows(&stage, &["Step 1 of 4", "Who is it for?", "Somebody new"]);
    assert!(!enabled(&stage, "Next"));
    stage.tick("bob");
    stage.click("Next");
    shows(
        &stage,
        &["What may bob do?", "Never: your other rooms", "build-box"],
    );
    assert!(!enabled(&stage, "Next"), "no machine is ticked");
    stage.tick("desk");
    stage.tick("Full access");
    stage.click("Next");
    shows(
        &stage,
        &["1 hour", "7 days", "Until I end it", "These still ask you"],
    );
    stage.tick("Remove an agent");
    assert!(stage.describes("bob does this without you."));
    stage.click("Next");
    shows(
        &stage,
        &[
            "This is a high risk",
            "Type the name of the person: bob",
            "desk: 3 agents",
        ],
    );
    assert!(!enabled(&stage, GIVE));
    stage.write("Bob");
    stage.key(Key::Enter);
    assert!(!enabled(&stage, GIVE), "the password is missing");
    stage.write("wrong");
    assert!(enabled(&stage, GIVE));
    stage.key(Key::Enter);
    stage.wait_for("This is not your murmur password.");
    assert!(given(&stage).is_empty());
    assert!(!enabled(&stage, GIVE), "it is not kept");

    stage.write(data::PASSWORD);
    stage.key(Key::Enter);
    stage.wait_for("bob has full access now");
    hides(&stage, &["Step 4 of 4"]);
    let [
        ShareAsk::Give {
            with,
            level,
            machines,
            millis,
            trusted,
        },
    ] = &given(&stage)[..]
    else {
        panic!("{:?}", given(&stage));
    };
    assert_eq!((with.as_str(), *level), ("bob", ShareLevel::Full));
    assert_eq!(machines, &[data::label("desk")]);
    assert_eq!(*millis, Some(8 * HOUR));
    assert_eq!(trusted, &[Danger::RemoveAgent]);
    stage.wait_for("End the access of bob");
}

#[test]
fn another_time_has_to_be_clear_before_it_goes_on() {
    let mut stage = stage(owner(None));
    people(&mut stage);
    stage.reach("Give bob access");
    stage.tick("desk");
    stage.click("Next");
    stage.reach("Another time");
    shows(&stage, &["How long", "Write a number with m, h or d"]);
    stage.click("Next");
    shows(&stage, &["Step 2 of 3"]);
    stage.click("How long");
    stage.write("3h");
    hides(&stage, &["Write a number with m, h or d"]);
    stage.click("Next");
    stage.write(data::PASSWORD);
    stage.click("Let bob view for 3 hours");
    stage.wait_for("bob can view now");
    let [ShareAsk::Give { millis, .. }] = &given(&stage)[..] else {
        panic!("{:?}", given(&stage));
    };
    assert_eq!(*millis, Some(3 * HOUR));
}

#[test]
fn a_refusal_keeps_the_sheet_and_says_what_to_do() {
    let mut state = owner(None);
    state.shares.refuse = Some(data::failure("share.no_such_guest", "x", "y", "z"));
    let mut stage = stage(state);
    people(&mut stage);
    stage.reach("Give bob access");
    shows(&stage, &["Step 1 of 3", "What may bob do?"]);
    stage.tick("desk");
    stage.click("Next");
    hides(&stage, &["These still ask you"]);
    stage.click("Next");
    shows(&stage, &["bob can read all messages of these agents"]);
    hides(&stage, &["This is a high risk", "Type the name"]);
    stage.write(data::PASSWORD);
    stage.click("Let bob view for 8 hours");
    stage.wait_for("is not in this room any more");
    shows(&stage, &["Invite bob again", "Step 3 of 3"]);
}

#[test]
fn the_owner_sees_who_has_access_and_what_they_did_and_ends_it() {
    let mut stage = stage(owner(Some(ShareLevel::Full)));
    stage.wait_for("bob has full access in home, 7 h 5");
    for view in ["Chats", "Rooms", "Settings"] {
        stage.view(view);
        shows(&stage, &["bob has full access, ", "End the access of bob"]);
    }
    people(&mut stage);
    stage.wait_for("What bob did");
    shows(
        &stage,
        &[
            "Full access, until",
            "On desk",
            "Wrote to reviewer: Use the list for Switzerland.",
            "Something that only a newer murmur knows",
        ],
    );
    hides(&stage, &["Removed old-prices"]);
    stage.reach("Show more of what bob did");
    shows(&stage, &["Removed old-prices"]);

    stage.press_line("End the access of bob");
    shows(&stage, &["bob stays in the room", "cannot be taken back"]);
    stage.click("End access now");
    stage.wait_for("The access of bob ended");
    assert!(matches!(&given(&stage)[..], [ShareAsk::End { with }] if with.as_str() == "bob"));
    stage.settle();
    hides(&stage, &["End the access of bob", "has full access"]);
    // What they did stays.
    shows(&stage, &["What bob did"]);
}

#[test]
fn a_time_that_is_kept_is_offered_when_access_changes() {
    let mut stage = stage(owner(Some(ShareLevel::Answer)));
    people(&mut stage);
    stage.reach("Change the access of bob");
    stage.click("Next");
    shows(&stage, &["As it is now, until"]);
    stage.click("Next");
    shows(&stage, &["If bob allows a command, it runs there"]);
    shows(&stage, &["Let bob view and answer until the same time"]);
}
