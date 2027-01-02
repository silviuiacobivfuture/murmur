//! Two machines that just met come into one group, and the one of before ends. What the
//! Human types in that moment must not end with it.

use murmur_proto::{FirstPin, NetChange, NetId};

use super::*;
use crate::{
    guard::check_password,
    human::{keep_password, proven_for},
    own::move_during,
};

async fn start() -> Machine {
    let machine = Machine::start(&Addresses::default(), timing()).await;
    let create = Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: false,
        pin: FirstPin::None,
    };
    machine.ask(create).await.unwrap();
    machine
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_typed_while_two_groups_become_one_stays_proven() {
    let machine = start().await;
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

#[tokio::test(flavor = "multi_thread")]
async fn a_net_named_while_two_groups_become_one_keeps_its_name() {
    let machine = start().await;
    let house = machine.hub.fleet.house().unwrap();
    let before = house.own.group().unwrap();
    let net = NetId {
        server: "https://control.example".into(),
        tailnet: "example.ts.net".into(),
    };
    let named = before.update(|engine| engine.name_net(net.clone(), "first".parse().unwrap(), 1));
    named.unwrap();
    crate::own::nets_in_step(&house, true).unwrap();

    let rename = Request::ChangeNets {
        change: NetChange::Rename {
            net: "first".parse().unwrap(),
            name: "second".parse().unwrap(),
        },
        password: Secret(PASSWORD.into()),
    };
    let (renamed, moved) = tokio::join!(
        machine.ask(rename),
        move_during(&house, async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            Ok(())
        }),
    );
    moved.unwrap();
    renamed.unwrap();
    let after = house.own.group().unwrap();
    let found = after.with(|active| active.engine.find_net(&"second".parse().unwrap()));
    assert_eq!(found.unwrap(), net);
}
