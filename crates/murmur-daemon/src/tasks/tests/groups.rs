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

/// Phones have it installed, so nobody should have to do that again.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_goes_to_another_group_keeps_its_certificate_and_its_address() {
    let machine = start().await;
    let house = machine.hub.fleet.house().unwrap();
    crate::trust::set(&house, &machine.hub, true).unwrap();
    let secure = async || {
        for _ in 0..3000 {
            let roles = crate::hub::lock(&machine.hub.fleet.roles).clone();
            let trust = roles.trust.unwrap_or_default();
            if let (Some(url), [one, ..]) = (roles.secure_url, &trust.authorities[..]) {
                return (url, one.certificate.clone());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("there is no https");
    };
    let before = secure().await;
    move_during(&house, async { Ok(()) }).await.unwrap();
    // Until it looked at the new group.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(secure().await, before);
}

/// Each got its own invitation, and none of them makes another one useless.
#[tokio::test(flavor = "multi_thread")]
async fn many_machines_can_ask_for_a_place_at_the_same_moment() {
    let machine = start().await;
    let house = machine.hub.fleet.house().unwrap();
    let place = house.own.places().remove(0);
    let open = || {
        let listed = place
            .hub
            .with(|active| Ok::<_, DaemonError>(crate::invite::list(active)));
        listed.unwrap().len()
    };
    let ask = || crate::invite::issue(&place, None, true);
    let all = tokio::join!(ask(), ask(), ask(), ask(), ask());
    assert!(all.0.is_ok() && all.1.is_ok() && all.2.is_ok() && all.3.is_ok() && all.4.is_ok());
    assert_eq!(open(), 5);
    // However often they ask, there is an end.
    for _ in 0..40 {
        ask().await.unwrap();
    }
    assert_eq!(open(), 32);
    // One that the Human makes for a machine is the only one of its kind.
    crate::invite::issue(&place, None, false).await.unwrap();
    assert_eq!(open(), 1);
}
