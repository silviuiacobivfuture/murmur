//! Another network from afar: it stays only if the machine can be reached again.

use murmur_proto::*;

use super::{
    changes::PIN,
    control::{allow, code, control, on_beta, wanted},
    nets::{active, nets, two},
};
use crate::common::*;

fn use_work() -> Request {
    Request::ChangeNets {
        change: NetChange::Use {
            net: "work".parse().unwrap(),
        },
        password: Secret::default(),
    }
}

/// Beta may work on both nets.
async fn ready() -> (Machine, Machine, murmur_client::Client) {
    let (a, b) = two().await;
    let change = NetChange::Allow {
        net: "work".parse().unwrap(),
        machine: "beta".parse().unwrap(),
        allowed: true,
    };
    let password = Secret(PASSWORD.into());
    a.ask(Request::ChangeNets { change, password })
        .await
        .unwrap();
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    // That comes on another way than the PIN.
    for left in (0..300).rev() {
        let trusted = nets(&b).await.trusted;
        let mut work = trusted.iter().filter(|net| net.name.as_str() == "work");
        if work.any(|net| net.machines.iter().any(|one| one.as_str() == "beta")) {
            break;
        }
        assert!(left > 0, "beta never heard of it: {trusted:?}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(None, Some(PASSWORD))).await.unwrap();
    (a, b, human)
}

fn trial(machine: &Machine) -> String {
    let file = machine.folder.path().join("data/trial.json");
    std::fs::read_to_string(file).unwrap_or_default()
}

async fn until(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..3000 {
        if is_so() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_net_stays_once_the_asker_reaches_the_machine_there() {
    let (a, b, mut human) = ready().await;
    let warned = control(&mut human, on_beta(use_work())).await;
    assert!(matches!(warned, ControlReply::Warns { lines } if lines.len() == 2));
    assert_eq!(active(&b), "home");
    let sure = wanted(use_work(), None, true, None);
    let ControlReply::Trying { id, .. } = control(&mut human, sure).await else {
        panic!("it is not tried");
    };
    until("beta is on the other net", || active(&b) == "work").await;
    // Beta connects from there by itself, and alpha says so.
    a.until("beta is there again", all_online(2)).await;
    until("it was kept", || trial(&b) == "null").await;
    assert_eq!(active(&b), "work");
    let keep = Request::Control(ControlAsk::Keep {
        machine: "beta".parse().unwrap(),
        id,
    });
    assert_eq!(code(&mut human, keep).await, "control.no_trial");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_nobody_reaches_goes_back_also_after_a_restart() {
    let (mut a, mut b, mut human) = ready().await;
    let sure = wanted(use_work(), None, true, None);
    control(&mut human, sure).await;
    // Alpha is gone, so nobody confirms it.
    a.stop().await;
    until("beta is on the other net", || {
        trial(&b).contains("\"is_there\":true")
    })
    .await;
    b.stop().await;
    // Time passes.
    let text = trial(&b);
    let at = text.find("\"until\":").unwrap() + 8;
    let end = at + text[at..].find(',').unwrap();
    let past = format!("{}5{}", &text[..at], &text[end..]);
    std::fs::write(b.folder.path().join("data/trial.json"), past).unwrap();
    b.resume().await;
    until("beta went back", || active(&b) == "home").await;
    until("nothing is tried", || trial(&b) == "null").await;
    a.resume().await;
    a.until("beta is there again", all_online(2)).await;
}
