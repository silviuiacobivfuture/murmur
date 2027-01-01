//! The key is typed at one machine, for the main machine. It is kept nowhere else.

use murmur_proto::{Area, ControlAsk, ControlReply, PlaneAsk, Reply, Request, Secret, Status};

use super::{
    allowed::{PIN, human, with_pin},
    common::{Addresses, Machine, PASSWORD, all_online},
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

/// The Human says yes at one machine for the changes of alpha.
async fn permit(at: &Machine) {
    let permit = ControlAsk::Permit {
        machine: "alpha".parse().unwrap(),
        allowed: true,
        parts: vec![Area::Control],
        folders: None,
        password: Some(Secret(PASSWORD.into())),
    };
    let reply = human(at, Request::Control(permit)).await.unwrap();
    let Reply::Control(ControlReply::Permitted { parts }) = reply else {
        panic!("unexpected {reply:?}");
    };
    assert!(parts.iter().all(|part| part.problem.is_none()), "{parts:?}");
}

/// Two machines that just met come into one group, which closes the one of before.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_counts_also_while_the_groups_become_one() {
    let mut tries = tokio::task::JoinSet::new();
    for _ in 0..6 {
        tries.spawn(async {
            let addresses = Addresses::default();
            let a = Machine::start(&addresses).await;
            let b = Machine::start(&addresses).await;
            a.create("alpha").await;
            a.set_pin(None, Some(PIN)).await;
            b.join("beta", PASSWORD).await.unwrap();
            b.until("both", |status| all_online(2)(status) && status.pin_set)
                .await;
            let is_one = |status: &Status| {
                let login = status.login.as_ref();
                login.is_some_and(|login| login.machines.len() == 2)
            };
            let mut count = 0;
            while !(is_one(&a.status().await) && is_one(&b.status().await)) {
                permit(&b).await;
                count += 1;
            }
            count
        });
    }
    let counts = tries.join_all().await;
    assert!(counts.iter().any(|count| *count > 0), "{counts:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_for_the_main_machine_leaves_nothing_where_it_was_typed() {
    let fake = plane();
    fake.world.lock().unwrap().add("One can log in");
    let (mut a, mut b, _log) = with_pin().await;
    let refused = human(&b, on_alpha(connect(&fake))).await.unwrap_err();
    assert_eq!(refused.code, "control.not_allowed");
    permit(&b).await;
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
