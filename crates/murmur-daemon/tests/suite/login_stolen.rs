//! What a machine that was lost or taken over tries in the group of the Human's machines.

use murmur_proto::*;

use super::{changes::PIN, login::secret, ssh::with_pin};
use crate::common::{raw, thief::Thief, *};

/// Every machine of the room hears the mark of the password. It opens no group.
#[tokio::test(flavor = "multi_thread")]
async fn the_mark_of_the_password_brings_no_machine_into_the_group() {
    let (mut a, mut b) = with_pin().await;
    let is_one = |status: &Status| status.login.as_ref().unwrap().machines.len() == 2;
    b.until("one group", is_one).await;
    let thief = Thief::takes(&mut a, &b).await;
    let take_in = PeerAsked::Own(PeerOwn::TakeIn {
        proof: raw::mark(&a),
    });
    let answer = thief.ask(&take_in, None).await;
    let PeerAnswer::Failed(failure) = &answer else {
        panic!("{answer:?}");
    };
    assert_eq!(failure.code, "login.other_password");
    let guess = Some((Knows::Password, "words of the thief"));
    let answer = thief.ask(&take_in, guess).await;
    let PeerAnswer::Unproven(ProofProblem::WrongPassword(_)) = &answer else {
        panic!("{answer:?}");
    };
    b.stop().await;
}

/// It told no room that it is in, and has another name there.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_machine_that_hides_in_a_room_is_told() {
    let (mut a, mut b) = with_pin().await;
    let is_one = |status: &Status| status.login.as_ref().unwrap().machines.len() == 2;
    a.until("one group", is_one).await;
    let rename = Request::RenameMachine {
        machine: "beta".parse().unwrap(),
        name: "printer".parse().unwrap(),
    };
    a.unlocked(PIN).await.request(&rename).await.unwrap();
    b.stop().await;
    a.stop().await;
    a.as_own = true;
    raw::set(&a, "own_rooms", &(0u64, Vec::<OwnRooms>::new()));
    a.as_own = false;
    a.resume().await;
    let remove = Request::Login(LoginAsk::Remove {
        machine: "beta".parse().unwrap(),
        password: secret(PASSWORD),
    });
    let Reply::Login(LoginReply::Removed { missed }) = a.ask(remove).await.unwrap() else {
        panic!("no answer about the rooms");
    };
    assert_eq!(missed, ["home".parse().unwrap()]);
}
