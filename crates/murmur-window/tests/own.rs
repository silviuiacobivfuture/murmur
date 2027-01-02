//! The murmur password and the machines of the Human, in the settings of the window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{LoginAsk, Request, Status};
use support::{
    data::PASSWORD,
    look::{hides, shows},
    own,
    stage::Stage,
};

const NEW: &str = "a much better password";

fn settings(fill: fn(&mut Status)) -> Stage {
    let mut state = support::people::shared();
    fill(&mut state.status);
    let mut stage = Stage::new(Some(state), (1120.0, 5000.0));
    stage.setting("Access");
    stage.settle();
    stage
}

fn worried(status: &mut Status) {
    own::worries(status, 1_900_000_000_000);
}

fn asked(stage: &Stage) -> Vec<LoginAsk> {
    let all = stage
        .seen()
        .into_iter()
        .filter_map(|request| match request {
            // The window holds a key once it is logged in.
            Request::Login(
                LoginAsk::Key | LoginAsk::Use { .. } | LoginAsk::Show | LoginAsk::Nets,
            ) => None,
            Request::Login(ask) => Some(ask),
            _ => None,
        });
    all.collect()
}

fn fill(stage: &mut Stage, name: &str, text: &str) {
    stage.reach(name);
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write(text);
}

#[test]
fn a_machine_goes_everywhere_with_the_password_and_then_the_password_is_a_question() {
    let mut stage = settings(own::calm);
    stage.click("Remove laptop everywhere");
    shows(&stage, &["Remove laptop everywhere?", "leaves every room"]);
    stage.click("Remove everywhere");
    assert!(asked(&stage).is_empty());
    fill(&mut stage, "Murmur password", "not the password");
    stage.key(Key::Enter);
    stage.settle();
    shows(&stage, &["that is not the password"]);
    fill(&mut stage, "Murmur password", PASSWORD);
    stage.click("Remove everywhere");
    stage.settle();
    let asked = asked(&stage);
    assert!(
        matches!(&asked[..], [LoginAsk::Remove { .. }, LoginAsk::Remove { machine, .. }]
            if machine.as_str() == "laptop"),
        "{asked:?}"
    );
    shows(
        &stage,
        &[
            "laptop left all your machines and rooms",
            "In the room client a machine has the same name",
        ],
    );
    stage.click("Change the password");
    stage.settle();
    shows(
        &stage,
        &["Change your murmur password", "Password until now"],
    );
}

#[test]
fn a_forgotten_password_gets_a_new_one_and_anybody_can_stop_it() {
    let mut stage = settings(own::calm);
    stage.act("Change the password, or log out", "Forgot the password");
    shows(&stage, &["It counts after 24 hours"]);
    fill(&mut stage, "New murmur password", NEW);
    fill(&mut stage, "The same again", "another one here");
    shows(&stage, &["The two passwords differ"]);
    fill(&mut stage, "The same again", NEW);
    stage.key(Key::Enter);
    stage.settle();
    assert!(matches!(&asked(&stage)[..], [LoginAsk::Forgot { new }] if new.0 == NEW));
    shows(&stage, &["The new password counts in 24 hours"]);

    let mut stage = settings(worried);
    stage.click("Stop it");
    stage.settle();
    assert_eq!(asked(&stage), [LoginAsk::Stop]);
    hides(&stage, &["A new password was chosen on laptop"]);
}

#[test]
fn this_machine_joins_the_others_and_chooses_its_rooms() {
    let mut stage = settings(own::calm);
    stage.click("Find my other machines");
    stage.settle();
    shows(&stage, &["laptop, tablet", "1 computer did not answer"]);
    fill(&mut stage, "Murmur password of this machine now", NEW);
    fill(
        &mut stage,
        "Murmur password of the other machines",
        PASSWORD,
    );
    stage.click("Join");
    stage.settle();
    shows(
        &stage,
        &[
            "Rooms on this machine",
            "This machine is in it",
            "Somebody invited you to it.",
        ],
    );
    stage.click("shop, on laptop, tablet");
    stage.click("garden, on laptop, tablet");
    // The password is still the one that was typed a moment ago.
    stage.click("Come in");
    stage.settle();
    let asked = asked(&stage);
    let [
        LoginAsk::Find,
        LoginAsk::Join {
            through, current, ..
        },
        LoginAsk::Rooms,
        LoginAsk::Enter { rooms, .. },
    ] = &asked[..]
    else {
        panic!("{asked:?}")
    };
    assert_eq!(through.to_string(), "100.64.0.7:47800");
    assert_eq!(current.as_ref().unwrap().0, NEW);
    assert_eq!(rooms, &[[2; 16], [4; 16]]);
    shows(&stage, &["Comes in by itself"]);
}

/// Each warning leads from Home to where it can be answered.
#[test]
fn what_is_wrong_with_the_password_is_on_home() {
    let mut stage = settings(worried);
    stage.view("Inbox");
    shows(
        &stage,
        &[
            "A new password was chosen on laptop",
            "Your password changed on another machine",
        ],
    );
    stage.click_on("tablet has another password");
    stage.settle();
    shows(&stage, &["Take its password"]);
    stage.click("Take its password");
    stage.settle();
    shows(&stage, &["Join your other machines"]);
}

#[test]
fn a_machine_that_was_off_asks_for_the_password_from_before() {
    let mut stage = settings(worried);
    stage.click("Enter it");
    stage.settle();
    shows(
        &stage,
        &[
            "Enter the password from before",
            "Enter the one from before the change",
            "Murmur password from before",
        ],
    );
    hides(&stage, &["The window then stays logged in"]);
}

#[test]
fn the_human_logs_out_here_or_everywhere() {
    let mut stage = settings(own::calm);
    stage.act("Change the password, or log out", "Log out");
    stage.settle();
    shows(
        &stage,
        &["You are not logged in", "You are logged out in this window"],
    );
    stage.act("Change the password, or log out", "Log out everywhere");
    stage.settle();
    let outs = [false, true].map(|everywhere| LoginAsk::Out { everywhere });
    assert_eq!(asked(&stage), outs);
}
