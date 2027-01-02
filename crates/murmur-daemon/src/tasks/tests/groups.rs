//! Two machines that just met come into one group, and the one of before ends. What the
//! Human types in that moment must not end with it.

use murmur_proto::{FirstPin, NetChange, NetId, PlaneAsk};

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

/// The key of an account is lost for ever otherwise, and nobody reads Plane.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_human_sets_while_two_groups_become_one_stays() {
    let fake = super::plane::plane();
    let machine = start().await;
    let house = machine.hub.fleet.house().unwrap();
    let connect = PlaneAsk::Connect {
        address: fake.address.clone(),
        workspace: "team".into(),
        key: Secret(fake.key.clone()),
        you: None,
        own_account: true,
        name: None,
        account: None,
        switch: false,
    };
    let count = || crate::plane::accounts_here(&house);
    assert_eq!(count(), 0);
    let before = house.own.group().unwrap();
    move_during(&house, async {
        // The machines there tell their keys at once, and only once.
        let next = house.own.places().pop().unwrap();
        assert!(!crate::own::is_place(&next.hub));
        assert!(crate::own::is_or_will_be_place(&next.hub));
        assert!(!crate::own::is_or_will_be_place(&machine.hub));
        machine.ask(Request::Plane(connect)).await.unwrap();
        crate::trust::set(&house, &machine.hub, true)?;
        machine
            .ask(Request::SetWeb { enabled: false })
            .await
            .unwrap();
        Ok(())
    })
    .await
    .unwrap();
    assert!(!Arc::ptr_eq(&before, &house.own.group().unwrap()));
    crate::plane::settle(&house).unwrap();
    assert_eq!(count(), 1, "the account is lost");
    let roles = || crate::hub::lock(&machine.hub.fleet.roles).clone();
    for _ in 0..3000 {
        if roles().trust.is_some_and(|trust| trust.wanted) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        roles().trust.unwrap().wanted,
        "the certificate is off again"
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(machine.status().await.web.is_none(), "the page is on again");
}
