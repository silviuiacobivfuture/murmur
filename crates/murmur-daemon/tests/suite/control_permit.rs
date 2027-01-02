//! One yes for settings, new agents and SSH, and what is open on each machine.

use murmur_client::Client;
use murmur_proto::*;

use super::{
    changes::PIN,
    control::{beta, code, control, on_beta, secret},
    ssh::with_pin,
};
use crate::common::{claude::*, *};

fn permit(machine: &str, allowed: bool, parts: &[Area], password: Option<&str>) -> Request {
    Request::Control(ControlAsk::Permit {
        machine: machine.parse().unwrap(),
        allowed,
        parts: parts.to_vec(),
        folders: None,
        password: password.map(secret),
    })
}

async fn permitted(client: &mut Client, request: Request) -> Vec<(Area, Option<String>)> {
    match control(client, request).await {
        ControlReply::Permitted { parts } => {
            let parts = parts.into_iter();
            parts
                .map(|one| (one.part, one.problem.map(|problem| problem.code)))
                .collect()
        }
        other => panic!("unexpected {other:?}"),
    }
}

async fn permits(client: &mut Client) -> Vec<Permits> {
    match control(client, Request::Control(ControlAsk::Permits)).await {
        ControlReply::Permits { machines } => machines,
        other => panic!("unexpected {other:?}"),
    }
}

fn states(permits: &Permits) -> Vec<Allowed> {
    permits.parts.iter().map(|part| part.allowed).collect()
}

const ALL_OPEN: [(Area, Option<String>); 3] = [
    (Area::Control, None),
    (Area::Starts, None),
    (Area::Ssh, None),
];

#[tokio::test(flavor = "multi_thread")]
async fn one_yes_opens_all_three_and_one_no_closes_them() {
    use Allowed::{No, Paused, Yes};
    let (a, mut b) = with_pin().await;
    let _claude = Claude::install(&mut b, quick()).await;
    a.until("beta is back", all_online(2)).await;
    let mut human = a.unlocked(PIN).await;
    let open = |password| permit("beta", true, &[], password);
    // A program knows no PIN, and may not even look.
    assert_eq!(a.code(open(Some(PASSWORD))).await, "control.locked");
    let look = Request::Control(ControlAsk::Permits);
    assert_eq!(a.code(look).await, "control.locked");

    assert_eq!(code(&mut human, open(None)).await, "proof.password");
    let wrong = open(Some("some other words"));
    // It stops at the first one, so that one mistake counts once.
    for _ in 0..3 {
        let refused = code(&mut human, wrong.clone()).await;
        assert_eq!(refused, "proof.wrong_password");
    }
    assert_eq!(states(&permits(&mut human).await[1]), [No, No, No]);
    let done = permitted(&mut human, open(Some(PASSWORD))).await;
    assert_eq!(done, ALL_OPEN);
    let found = permits(&mut human).await;
    assert!(found[0].is_this && found[1].machine == beta());
    assert_eq!(states(&found[0]), [No, No, No]);
    assert_eq!(states(&found[1]), [Yes, Yes, Yes]);
    assert!(found[1].parts.iter().all(|part| !part.terms.is_empty()));
    // It really counts, for each of them.
    let rule = Request::Route(RouteAsk::Set { always_ask: true });
    control(&mut human, on_beta(rule)).await;
    let new = Request::Start(StartAsk::New {
        machine: beta(),
        agent: NewAgent::default(),
    });
    human.request(&new).await.unwrap();

    // Another PIN pauses all of them, and the password goes on with all.
    a.set_pin(Some(PIN), Some("7071")).await;
    let paused = async {
        loop {
            let mut human = a.unlocked("7071").await;
            if states(&permits(&mut human).await[1]) == [Paused, Paused, Paused] {
                return human;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    };
    let mut human = tokio::time::timeout(PATIENCE, paused).await.unwrap();
    let done = permitted(&mut human, open(Some(PASSWORD))).await;
    assert_eq!(done, ALL_OPEN);

    // A part alone, and then all, without any PIN.
    let mut anybody = a.client().await;
    permitted(&mut anybody, permit("beta", false, &[Area::Ssh], None)).await;
    assert_eq!(states(&permits(&mut human).await[1]), [Yes, Yes, No]);
    permitted(&mut anybody, permit("beta", false, &[], None)).await;
    assert_eq!(states(&permits(&mut human).await[1]), [No, No, No]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_part_that_cannot_open_keeps_no_other_one_out_and_a_machine_can_be_off() {
    let (a, mut b) = with_pin().await;
    let mut human = a.unlocked(PIN).await;
    // This daemon knows no way to start a Claude.
    let done = permitted(&mut human, permit("beta", true, &[], Some(PASSWORD))).await;
    assert!(done[0].1.is_none() && done[1].1.is_some() && done[2].1.is_none());
    let done = permitted(&mut human, permit("alpha", true, &[Area::Control], None)).await;
    assert_eq!(done, ALL_OPEN[..1]);

    b.stop().await;
    a.until("beta is away", |status| !all_online(2)(status))
        .await;
    let away = code(&mut human, permit("beta", true, &[], Some(PASSWORD))).await;
    assert_eq!(away, "control.away");
    assert!(a.status().await.waiting.is_empty());
    let found = permits(&mut human).await;
    assert!(found[1].parts.is_empty());
    let problem = found[1].problem.as_ref().unwrap();
    assert_eq!(problem.code, "control.away");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_offer_comes_once_and_only_with_a_pin() {
    let (a, mut b) = pair().await;
    assert!(!a.status().await.offers_permits);
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    assert!(a.status().await.offers_permits && b.status().await.offers_permits);
    // A yes answers it, and so does a no, for this machine only.
    let mut human = a.unlocked(PIN).await;
    permitted(&mut human, permit("alpha", true, &[Area::Ssh], None)).await;
    assert!(!a.status().await.offers_permits);
    assert!(b.status().await.offers_permits);
    b.ask(Request::Control(ControlAsk::NotNow)).await.unwrap();
    assert!(!b.status().await.offers_permits);
    b.stop().await;
    b.resume().await;
    assert!(!b.status().await.offers_permits);
    // Nothing opened by itself.
    a.until("beta is back", all_online(2)).await;
    let found = permits(&mut human).await;
    assert_eq!(states(&found[1]), [Allowed::No; 3]);
}
