//! Two machines that just met come into one group, and the one of before ends. What the
//! Human types in that moment must not end with it.

use murmur_proto::FirstPin;

use super::*;
use crate::{
    guard::check_password,
    human::{keep_password, proven_for},
    own::move_during,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_password_typed_while_two_groups_become_one_stays_proven() {
    let machine = Machine::start(&Addresses::default(), timing()).await;
    let create = Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: false,
        pin: FirstPin::None,
    };
    machine.ask(create).await.unwrap();
    let hub = &machine.hub;
    let house = hub.fleet.house().unwrap();
    let before = house.own.group().unwrap();
    // Nobody typed it there, as after an update from an older murmur.
    let forget = before.with(|active| keep_password(&active.engine, None));
    forget.unwrap();
    assert!(proven_for(hub).unwrap().is_none());

    let typed = check_password(hub, Secret(PASSWORD.into()));
    move_during(&house, typed).await.unwrap();
    let after = house.own.group().unwrap();
    assert!(!Arc::ptr_eq(&before, &after), "it did not move");
    assert!(proven_for(hub).unwrap().is_some(), "it is forgotten");
}
