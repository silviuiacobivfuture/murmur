//! The key is typed at one machine, for the main machine. It is kept nowhere else.

use murmur_proto::{Area, ControlAsk, ControlReply, PlaneAsk, Reply, Request, Secret};

use super::{
    allowed::{human, with_pin},
    common::{PASSWORD, all_online},
    daemons::{asks, connect, files, has_key, has_text},
    *,
};

fn on_alpha(ask: PlaneAsk) -> Request {
    Request::Control(ControlAsk::Do {
        machine: "alpha".parse().unwrap(),
        room: None,
        change: Box::new(Request::Plane(ask)),
        sure: false,
        password: None,
    })
}

fn answer(reply: Reply) -> Reply {
    match reply {
        Reply::Control(ControlReply::Done { answer }) => *answer,
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_for_the_main_machine_leaves_nothing_where_it_was_typed() {
    let fake = plane();
    fake.world.lock().unwrap().add("One can log in");
    let (mut a, mut b, _log) = with_pin().await;
    let refused = human(&b, on_alpha(connect(&fake))).await.unwrap_err();
    assert_eq!(refused.code, "control.not_allowed");
    let permit = ControlAsk::Permit {
        machine: "alpha".parse().unwrap(),
        allowed: true,
        parts: vec![Area::Control],
        folders: None,
        password: Some(Secret(PASSWORD.into())),
    };
    let Reply::Control(ControlReply::Permitted { parts }) =
        human(&b, Request::Control(permit)).await.unwrap()
    else {
        panic!("no answer");
    };
    assert!(parts.iter().all(|part| part.problem.is_none()), "{parts:?}");
    let check = PlaneAsk::Check {
        address: fake.address.clone(),
        key: Secret(fake.key.clone()),
        workspace: Some("team".into()),
    };
    let found = answer(human(&b, on_alpha(check)).await.unwrap());
    assert!(matches!(found, Reply::PlaneCheck(_)), "{found:?}");
    let done = answer(human(&b, on_alpha(connect(&fake))).await.unwrap());
    assert_eq!(done, Reply::Done);
    for machine in [&a, &b] {
        machine.until("alpha asks", asks("alpha")).await;
    }
    // Here nobody has to let the main machine have it first.
    assert!(b.status().await.changes.is_empty());
    assert!(has_key(&a).await);
    assert!(!has_key(&b).await);

    // It does not wait anywhere for a machine that is off.
    a.stop().await;
    b.until("alpha is away", |status| !all_online(2)(status))
        .await;
    let away = human(&b, on_alpha(connect(&fake))).await.unwrap_err();
    assert_eq!(away.code, "control.away");
    b.stop().await;
    for machine in [&a, &b] {
        let mut all = Vec::new();
        files(&machine.folder.path().join("data"), &mut all);
        assert!(all.iter().all(|file| !has_text(file, &fake.key)));
    }
}
