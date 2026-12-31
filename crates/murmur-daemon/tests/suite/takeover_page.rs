//! Takeovers that are answered on the page, over its real connection, and a main
//! machine that comes back or never does.

use std::time::Duration;

use murmur_client::Client;
use murmur_proto::{Holding, Reply, Request, Role, Secret, Status};

use super::takeover::{a_while, answer, ask, home, nothing_asked, shown};
use crate::common::{browser::Browser, pages::*, *};

fn unlock(pin: &str) -> String {
    format!(r#"{{"pin":"{pin}"}}"#)
}

#[tokio::test(flavor = "multi_thread")]
async fn one_answer_on_the_page_is_enough() {
    let [a, b, c] = with_page().await;
    let phone = Browser::pair(&a, "pixel").await;
    phone.done("role", r#"{"role":"main","to":"beta"}"#).await;
    let request = shown(&a, Role::Main).await;
    assert!(request.is_page && request.is_side);
    assert!(!shown(&b, Role::Main).await.is_page);
    // It asked, which is no answer.
    a_while().await;
    assert!(!shown(&a, Role::Main).await.holder_accepted);
    assert_eq!(phone.answer(request.id, true).await.0, 204);
    page_of(&b).await;
    for machine in [&a, &b, &c] {
        machine
            .until("beta is main", is("beta", Holding::Here, None))
            .await;
    }
    nothing_asked(&[&a, &b, &c]).await;
    // The old page is a signpost, where nothing can be answered.
    until_signpost(&phone.host, "beta").await;
    let (status, answer) = phone.post("role", r#"{"role":"main","to":"alpha"}"#).await;
    assert_eq!(status, 409, "{answer}");
    assert!(answer.contains("main.elsewhere"), "{answer}");

    // On the page of one machine, about where new leads of another room start.
    let phone = Browser::pair(&b, "pixel").await;
    phone.done("role", r#"{"role":"home","to":"gamma"}"#).await;
    let request = shown(&b, Role::Lead).await;
    assert_eq!(request.holder.as_str(), "alpha");
    assert!(request.is_page && !request.is_side);
    assert_eq!(phone.answer(request.id, true).await.0, 204);
    for machine in [&a, &b, &c] {
        machine.until("gamma is home", home("gamma")).await;
    }
    nothing_asked(&[&a, &b, &c]).await;
    // It can refuse there as well.
    phone.done("role", r#"{"role":"home","to":"alpha"}"#).await;
    let id = shown(&b, Role::Lead).await.id;
    assert_eq!(phone.answer(id, false).await.0, 204);
    nothing_asked(&[&a, &b, &c]).await;
    assert!(home("gamma")(&a.status().await));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_asks_for_the_pin_and_a_removed_phone_has_no_say() {
    let [a, b] = with_page().await;
    let phone = Browser::pair(&a, "pixel").await;
    let stolen = Browser::pair(&a, "old").await;
    let new = Some(Secret("4711".into()));
    let set = Request::SetPin {
        current: None,
        new,
        password: password(),
    };
    a.ask(set).await.unwrap();
    b.until("the PIN is known", |s| s.pin_set).await;
    let ask = r#"{"role":"main","to":"beta"}"#;
    let (status, said) = phone.post("role", ask).await;
    assert!(status == 409 && said.contains("control.locked"), "{said}");
    phone.done("unlock", &unlock("4711")).await;
    stolen.done("unlock", &unlock("4711")).await;
    phone.done("role", ask).await;
    let id = shown(&a, Role::Main).await.id;

    // What it unlocked goes with it.
    phone.done("revoke", r#"{"phone":"old"}"#).await;
    for allow in [true, false] {
        assert_eq!(stolen.answer(id, allow).await.0, 401);
    }
    // Without the PIN it can refuse, but not accept.
    phone.done("lock", "{}").await;
    let (status, said) = phone.answer(id, true).await;
    assert!(status == 409 && said.contains("control.locked"), "{said}");
    a_while().await;
    let request = shown(&b, Role::Main).await;
    assert!(!request.holder_accepted && !request.receiver_accepted);
    // `is_page` arrives also on the connection that gave the PIN.
    phone.done("unlock", &unlock("4711")).await;
    assert_eq!(phone.answer(id, true).await.0, 204);
    page_of(&b).await;
    a.until("beta is main", is("beta", Holding::Here, None))
        .await;
}

/// It asks once, after it stayed for a while. Nothing moves by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_main_machine_that_is_back_asks_and_gets_the_role() {
    let [mut a, b] = with_page().await;
    a.stop().await;
    let second = stands_in(&b, "beta").await;
    let phone = Browser::pair(&b, "pixel").await;
    a.resume().await;
    let request = shown(&b, Role::Main).await;
    let names = [&request.from, &request.holder, &request.to];
    assert_eq!(names.map(|name| name.as_str()), ["alpha", "beta", "alpha"]);
    assert!(request.is_page && !request.holder_away);
    // The order of those who stand in is written now, which gives nothing back.
    let order = || Request::SetMainOrder {
        order: vec!["beta".parse().unwrap()],
    };
    for machine in [&a, &b, &a, &b] {
        machine.ask(order()).await.unwrap();
        machine
            .ask(Request::SetWeb { enabled: true })
            .await
            .unwrap();
    }
    a_while().await;
    assert_eq!(page_of(&b).await, second);
    assert_eq!(a.status().await.web, None);
    // Refused, it does not ask again.
    assert_eq!(phone.answer(request.id, false).await.0, 204);
    nothing_asked(&[&a, &b]).await;
    tokio::time::sleep(quick().calm * 2).await;
    nothing_asked(&[&a, &b]).await;
    assert_eq!(page_of(&b).await, second);

    // The Human can still ask for it, and one answer on the phone will do.
    phone.done("role", r#"{"role":"main","to":"alpha"}"#).await;
    let id = shown(&b, Role::Main).await.id;
    assert_eq!(phone.answer(id, true).await.0, 204);
    page_of(&a).await;
    for machine in [&a, &b] {
        machine
            .until("alpha is main", is("alpha", Holding::Here, None))
            .await;
    }
    until_signpost(&second, "alpha").await;
    nothing_asked(&[&a, &b]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_returning_main_machine_can_be_accepted_on_both_computers() {
    let [mut a, b] = with_page().await;
    a.stop().await;
    stands_in(&b, "beta").await;
    a.resume().await;
    let id = shown(&b, Role::Main).await.id;
    shown(&a, Role::Main).await;
    a.ask(answer(id, true)).await.unwrap();
    a_while().await;
    assert_eq!(a.status().await.web, None, "beta has not said so");
    b.ask(answer(id, true)).await.unwrap();
    page_of(&a).await;
    b.until("alpha is main", is("alpha", Holding::Here, None))
        .await;
    nothing_asked(&[&a, &b]).await;
}

/// The Human is on the way, with a phone that is on the page of the machine that
/// stands in. The main machine will never answer.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_stands_in_can_become_the_main_machine_for_good() {
    let [mut a, mut b] = with_page().await;
    let ask_beta = r#"{"role":"main","to":"beta"}"#;
    a.stop().await;
    // Not before it was replaced.
    let early = b.code(ask(Role::Main, "beta")).await;
    assert_eq!(early, "role.holder_away");
    page_of(&b).await;
    let phone = Browser::pair(&b, "pixel").await;
    phone.done("role", ask_beta).await;
    let request = shown(&b, Role::Main).await;
    assert!(request.holder_away && request.is_page);
    assert_eq!(request.holder.as_str(), "alpha");
    // A program on that machine could say this, so it does not count.
    b.ask(answer(request.id, true)).await.unwrap();
    a_while().await;
    assert_eq!(main(&b.status().await).0, "alpha");
    assert!(shown(&b, Role::Main).await.receiver_accepted);

    // The other one is back before the answer, so it is asked itself.
    a.resume().await;
    nothing_asked(&[&b]).await;
    let (_, said) = phone.answer(request.id, true).await;
    assert!(said.contains("role."), "{said}");
    a_while().await;
    assert_eq!(main(&b.status().await).0, "alpha");
    a.stop().await;
    b.until(
        "beta stands in",
        is("alpha", Holding::Replaced, Some("beta")),
    )
    .await;
    // It asked for the role meanwhile, and went away again.
    nothing_asked(&[&b]).await;

    phone.done("role", ask_beta).await;
    let id = shown(&b, Role::Main).await.id;
    assert_eq!(phone.answer(id, true).await.0, 204);
    let here = is("beta", Holding::Here, None);
    b.until("beta is main", &here).await;
    nothing_asked(&[&b]).await;
    b.stop().await;
    b.resume().await;
    b.until("still", &here).await;

    // It finds out when it comes back, asks for nothing, and shows the way.
    a.resume().await;
    a.until("it knows", &here).await;
    a.until("no page here", |s| s.web.is_none()).await;
    tokio::time::sleep(quick().calm * 2).await;
    nothing_asked(&[&a, &b]).await;
    page_of(&b).await;
    assert_eq!(a.status().await.web, None);
    let own = facts(&a, "alpha").await.page_url.unwrap();
    until_signpost(&host(&own), "beta").await;
}

/// Whoever stands in is the holder for everybody else.
#[tokio::test(flavor = "multi_thread")]
async fn a_third_machine_gets_the_role_while_the_main_one_is_gone() {
    let [mut a, b, c] = with_page().await;
    let order = vec!["beta".parse().unwrap(), "gamma".parse().unwrap()];
    a.ask(Request::SetMainOrder { order }).await.unwrap();
    for machine in [&b, &c] {
        let ordered = |s: &Status| s.roles.order[0].as_str() == "beta";
        machine.until("the order is known", ordered).await;
    }
    a.stop().await;
    stands_in(&b, "beta").await;
    let phone = Browser::pair(&b, "pixel").await;
    phone.done("role", r#"{"role":"main","to":"gamma"}"#).await;
    let request = shown(&b, Role::Main).await;
    assert_eq!(request.holder.as_str(), "beta");
    assert!(!request.holder_away);
    assert_eq!(phone.answer(request.id, true).await.0, 204);
    page_of(&c).await;
    a.resume().await;
    for machine in [&a, &b, &c] {
        let there = is("gamma", Holding::Here, None);
        machine.until("gamma is main", there).await;
    }
    tokio::time::sleep(quick().calm * 2).await;
    nothing_asked(&[&a, &b, &c]).await;
}

/// The page is in one room, and new leads are to start elsewhere in another, where
/// each machine has a different key.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_answers_for_the_home_of_another_room() {
    let [a, b] = with_page().await;
    let office = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "bee".parse().unwrap(),
        password: Some(Secret(crate::common::PASSWORD.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    b.ask(office).await.unwrap();
    let rooms = b.status().await.rooms;
    let id = rooms.iter().find(|s| s.name.as_str() == "office");
    let id = id.unwrap().id.clone();
    let bytes: Vec<u8> = (0..16)
        .map(|at| u8::from_str_radix(&id[at * 2..at * 2 + 2], 16).unwrap())
        .collect();
    let through = *b.addresses.lock().unwrap().last().unwrap();
    let join = Request::Join {
        through,
        machine: "ay".parse().unwrap(),
        password: Secret(crate::common::PASSWORD.into()),
        room: Some(bytes.try_into().unwrap()),
        another: true,
    };
    a.ask(join).await.unwrap();
    let mut there: Client = b.client().await;
    let room = "office".into();
    there.request(&Request::Select { room }).await.unwrap();
    let seen = async |client: &mut Client| match client.request(&Request::Status).await {
        Ok(Reply::Status(status)) => status,
        other => panic!("unexpected {other:?}"),
    };
    let phone = Browser::pair(&a, "pixel").await;
    a_while().await;
    let asked = r#"{"role":"home","to":"ay"}"#;
    phone.done(&format!("{id}/role"), asked).await;
    let request = loop {
        if let Some(request) = seen(&mut there).await.role_requests.pop() {
            break request;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(request.holder.as_str(), "bee");
    let body = serde_json::json!({ "id": request.id, "allow": true });
    phone.done(&format!("{id}/answer"), &body.to_string()).await;
    let moved = async {
        while !home("ay")(&seen(&mut there).await) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, moved).await.unwrap();
}

/// The main machine is back and asks for its role, but the Human wants the one
/// that stands in to stay. The phone is on the only page there is.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_stands_in_can_stay_although_the_main_machine_is_back() {
    let [mut a, b] = with_page().await;
    a.stop().await;
    stands_in(&b, "beta").await;
    let phone = Browser::pair(&b, "pixel").await;
    a.resume().await;
    let id = shown(&b, Role::Main).await.id;
    assert_eq!(phone.answer(id, false).await.0, 204);
    nothing_asked(&[&a, &b]).await;
    phone.done("role", r#"{"role":"main","to":"beta"}"#).await;
    let request = shown(&b, Role::Main).await;
    assert!(!request.holder_away && request.is_page);
    assert_eq!(request.holder.as_str(), "alpha");
    shown(&a, Role::Main).await;
    // Not without the page: alpha is there and has to agree.
    b.ask(answer(request.id, true)).await.unwrap();
    a_while().await;
    assert_eq!(main(&a.status().await).0, "alpha");
    assert_eq!(phone.answer(request.id, true).await.0, 204);
    for machine in [&a, &b] {
        machine
            .until("beta is main", is("beta", Holding::Here, None))
            .await;
    }
    nothing_asked(&[&a, &b]).await;
    page_of(&b).await;
}

/// The same for where new leads start, which is not the page's machine.
#[tokio::test(flavor = "multi_thread")]
async fn a_home_that_is_gone_is_replaced_on_the_page() {
    let [a, b, mut c] = with_page().await;
    a.ask(ask(Role::Lead, "gamma")).await.unwrap();
    let id = shown(&a, Role::Lead).await.id;
    shown(&c, Role::Lead).await;
    for machine in [&a, &c] {
        machine.ask(answer(id, true)).await.unwrap();
    }
    for machine in [&a, &b, &c] {
        machine.until("gamma is home", home("gamma")).await;
    }
    nothing_asked(&[&a, &b, &c]).await;
    c.stop().await;
    let replaced = |s: &Status| {
        let home = s.roles.lead_on.as_ref().unwrap();
        home.standing_in.as_ref().map(|name| name.as_str()) == Some("alpha")
    };
    a.until("alpha stands in", replaced).await;
    let phone = Browser::pair(&a, "pixel").await;
    phone.done("role", r#"{"role":"home","to":"alpha"}"#).await;
    let request = shown(&a, Role::Lead).await;
    assert!(request.holder_away && request.is_page && !request.is_side);
    a.ask(answer(request.id, true)).await.unwrap();
    a_while().await;
    assert!(home("gamma")(&a.status().await), "only the page counts");
    assert_eq!(phone.answer(request.id, true).await.0, 204);
    a.until("alpha is home", home("alpha")).await;
    c.resume().await;
    for machine in [&a, &b, &c] {
        machine.until("alpha is home", home("alpha")).await;
    }
    a_while().await;
    assert!(home("alpha")(&c.status().await));
    nothing_asked(&[&a, &b, &c]).await;
}
