//! Moving the main machine, and where new leads start, between whole daemons.

use std::time::Duration;

use murmur_client::Client;
use murmur_core::Policy;
use murmur_daemon::Timing;
use murmur_proto::{
    Activity, EntryId, FACTS_PROTOCOL, Greeting, Holding, Reply, Request, Role, RoleRequest,
    Secret, Status, WORK_PROTOCOL,
};

use crate::common::{
    pages::*,
    raw::{Raw, hello_as, say_old_facts},
    *,
};

pub fn ask(role: Role, to: &str) -> Request {
    let to = to.parse().unwrap();
    Request::AskRole { role, to }
}

pub fn answer(id: EntryId, allow: bool) -> Request {
    Request::AnswerRole { id, allow }
}

/// The request that a machine shows, once it does.
pub async fn shown(machine: &Machine, role: Role) -> RoleRequest {
    let is_it = |request: &&RoleRequest| request.role == role;
    let open = |s: &Status| s.role_requests.iter().any(|r| is_it(&r));
    let status = machine.until("the request is shown", open).await;
    status.role_requests.iter().find(is_it).unwrap().clone()
}

pub async fn nothing_asked(machines: &[&Machine]) {
    for machine in machines {
        machine
            .until("nothing is asked", |s| s.role_requests.is_empty())
            .await;
    }
}

pub fn home(name: &str) -> impl Fn(&Status) -> bool {
    move |status| {
        let home = status.roles.lead_on.as_ref();
        home.is_some_and(|home| home.machine.as_str() == name)
    }
}

/// Waits until the Human is told about a problem, and returns what it says.
pub async fn problem(news: &mut Client, code: &str) -> String {
    let told = async {
        loop {
            if let Reply::Activity(Activity::Problem(problem)) = news.next().await.unwrap()
                && problem.code == code
            {
                return problem.message;
            }
        }
    };
    tokio::time::timeout(PATIENCE, told).await.unwrap()
}

/// Longer than several looks and answers take.
pub async fn a_while() {
    tokio::time::sleep(Duration::from_secs(2)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_moves_once_both_sides_accepted_whatever_the_policy_says() {
    let [a, b, c] = with_page().await;
    let first = page_of(&a).await;
    let auto = ["alpha", "beta", "gamma"].map(|name| Request::SetPolicy {
        scope: murmur_proto::Scope::Machine(name.parse().unwrap()),
        policy: Some(Policy::Auto),
    });
    a.loosen(&[&b, &c], &auto).await;
    // Whichever side is first, and wherever it was asked for.
    c.ask(ask(Role::Main, "beta")).await.unwrap();
    let id = shown(&c, Role::Main).await.id;
    for (machine, is_side) in [(&a, true), (&b, true), (&c, false)] {
        let request = shown(machine, Role::Main).await;
        assert_eq!((request.id, request.is_side), (id, is_side));
        assert_eq!(request.holder.as_str(), "alpha");
        assert_eq!(
            (request.from.as_str(), request.to.as_str()),
            ("gamma", "beta")
        );
        assert!(!request.holder_accepted && !request.receiver_accepted);
        assert!(machine.status().await.approvals.is_empty());
    }
    assert_eq!(c.code(answer(id, true)).await, "role.not_here");
    b.ask(answer(id, true)).await.unwrap();
    a.until("beta accepted", |s| s.role_requests[0].receiver_accepted)
        .await;
    a_while().await;
    assert!(a.status().await.web.is_some(), "one side is not enough");
    assert!(!shown(&b, Role::Main).await.is_side, "it has said so");
    a.ask(answer(id, true)).await.unwrap();
    let second = page_of(&b).await;
    for machine in [&a, &b, &c] {
        let there = is("beta", Holding::Here, None);
        let status = machine.until("beta is main", there).await;
        assert!(status.roles.main.unwrap().is_chosen);
    }
    nothing_asked(&[&a, &b, &c]).await;
    let page = until_signpost(&first, "beta").await;
    assert!(page.contains(&format!("href=\"http://{second}/\"")));

    // Where new leads start, with the other side first.
    b.ask(ask(Role::Lead, "gamma")).await.unwrap();
    let id = shown(&a, Role::Lead).await.id;
    a.ask(answer(id, true)).await.unwrap();
    shown(&c, Role::Lead).await;
    c.ask(answer(id, true)).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("gamma is home", home("gamma")).await;
    }
    nothing_asked(&[&a, &b, &c]).await;
    // That did not touch the page.
    assert_eq!(page_of(&b).await, second);
    let held = b.code(ask(Role::Lead, "gamma")).await;
    assert_eq!(held, "role.held");
}

/// Giving a role away is asked as well, since an agent could do it.
#[tokio::test(flavor = "multi_thread")]
async fn every_way_out_leaves_all_as_it_was() {
    let [a, mut b, c] = with_page().await;
    let first = page_of(&a).await;
    let all = [&a, &b, &c];
    for by in [0, 1] {
        a.ask(ask(Role::Main, "beta")).await.unwrap();
        let id = shown(&b, Role::Main).await.id;
        shown(&a, Role::Main).await;
        // What the other side said before does not matter.
        all[1 - by].ask(answer(id, true)).await.unwrap();
        all[by].ask(answer(id, false)).await.unwrap();
        nothing_asked(&all).await;
        for machine in [&a, &b] {
            assert_eq!(machine.code(answer(id, true)).await, "role.unknown");
            // Whoever did not look can read how it ended. A machine that knows both
            // answers stops asking before the word that it ended arrives.
            let is_told = |s: &Status| s.roles.ended.first().is_some_and(|one| one.id == id);
            let ended = machine.until("it says how it ended", is_told).await;
            assert_eq!(ended.roles.ended[0].to.as_str(), "beta");
        }
    }
    // Whoever asked can take it back, and so can both sides.
    for by in [&c, &a, &b] {
        c.ask(ask(Role::Main, "beta")).await.unwrap();
        let id = shown(by, Role::Main).await.id;
        by.ask(Request::CancelRole { id }).await.unwrap();
        nothing_asked(&all).await;
    }
    assert_eq!(b.code(ask(Role::Main, "alpha")).await, "role.held");
    assert_eq!(b.code(ask(Role::Main, "delta")).await, "machine.unknown");
    assert_eq!(page_of(&a).await, first);

    // The receiver goes away. Only its word is missing.
    c.ask(ask(Role::Main, "beta")).await.unwrap();
    let id = shown(&b, Role::Main).await.id;
    shown(&a, Role::Main).await;
    b.ask(answer(id, true)).await.unwrap();
    a.until("beta accepted", |s| s.role_requests[0].receiver_accepted)
        .await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(3)(s)).await;
    assert_eq!(a.code(answer(id, true)).await, "role.receiver_away");
    nothing_asked(&[&a, &c]).await;
    assert_eq!(a.code(answer(id, true)).await, "role.unknown");
    b.resume().await;
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
    }
    a_while().await;
    nothing_asked(&[&a, &b, &c]).await;
    assert_eq!(page_of(&a).await, first);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_does_not_outlive_its_time_or_its_holder() {
    let timing = Timing {
        role_request: Duration::from_secs(4),
        missing: Duration::from_secs(8),
        ..quick()
    };
    let [mut a, b] = with_page_in(timing).await;
    b.ask(ask(Role::Main, "beta")).await.unwrap();
    let id = shown(&b, Role::Main).await.id;
    // Each counts from when it heard of it, and the holder's clock is the one
    // that matters.
    shown(&a, Role::Main).await;
    b.ask(answer(id, true)).await.unwrap();
    nothing_asked(&[&b, &a]).await;
    let late = a.code(answer(id, true)).await;
    assert!(["role.unknown", "role.expired"].contains(&late.as_str()));

    // One that waited while the holder was off is not asked again.
    b.ask(ask(Role::Main, "beta")).await.unwrap();
    let id = shown(&a, Role::Main).await.id;
    b.ask(answer(id, true)).await.unwrap();
    a.until("beta accepted", |s| s.role_requests[0].receiver_accepted)
        .await;
    a.stop().await;
    a.resume().await;
    nothing_asked(&[&a, &b]).await;
    assert_eq!(a.code(answer(id, true)).await, "role.unknown");
    a_while().await;
    page_of(&a).await;
    let main = a.until("alpha", is("alpha", Holding::Here, None)).await;
    assert!(main.role_requests.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn of_two_requests_at_once_only_one_moves_the_role() {
    let [a, b, c] = with_page().await;
    let to = |name| ask(Role::Main, name);
    let (one, other) = tokio::join!(b.ask(to("beta")), c.ask(to("gamma")));
    // Each may not have heard of the other yet.
    assert!(one.is_ok() || other.is_ok());
    shown(&a, Role::Main).await;
    assert_eq!(a.code(to("beta")).await, "role.waiting");
    a_while().await;
    for request in a.status().await.role_requests {
        let to = if request.to.as_str() == "beta" {
            &b
        } else {
            &c
        };
        // The holder may have finished with the other one.
        let _ = a.ask(answer(request.id, true)).await;
        let _ = to.ask(answer(request.id, true)).await;
    }
    a.until("it moved", |s| main(s).0 != "alpha" && s.web.is_none())
        .await;
    nothing_asked(&[&a, &b, &c]).await;
    a_while().await;
    let (named, state, _) = main(&a.status().await);
    assert_eq!(state, Holding::Here);
    for machine in [&b, &c] {
        let there = is(&named, Holding::Here, None);
        let status = machine.until("the same one", there).await;
        let own = status.machines.iter().find(|m| m.is_this).unwrap();
        assert_eq!(status.web.is_some(), own.name.as_str() == named);
    }
}

/// The page of the new one cannot start after all.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_main_machine_that_does_not_report_in_loses_the_role_again() {
    let timing = Timing {
        report_in: Duration::from_secs(3),
        missing: Duration::from_secs(8),
        ..quick()
    };
    let [a, b] = with_page_in(timing).await;
    let first = page_of(&a).await;
    a.ask(ask(Role::Main, "beta")).await.unwrap();
    let id = shown(&b, Role::Main).await.id;
    let downloads = b.folder.path().join("data").join("downloads");
    let _ = std::fs::remove_dir_all(&downloads);
    std::fs::write(&downloads, "x").unwrap();
    let mut news = a.client().await;
    news.request(&Request::Subscribe).await.unwrap();
    for machine in [&b, &a] {
        machine.ask(answer(id, true)).await.unwrap();
    }
    problem(&mut news, "role.failed").await;
    for machine in [&a, &b] {
        let back = is("alpha", Holding::Here, None);
        machine.until("alpha has it again", back).await;
    }
    nothing_asked(&[&a, &b]).await;
    a_while().await;
    assert_eq!(page_of(&a).await, first);
    assert_eq!(b.status().await.web, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pin_is_needed_to_ask_accept_and_cancel_but_not_to_refuse() {
    let [a, b] = with_page().await;
    let pin = || Secret("4711".into());
    let set = Request::SetPin {
        current: None,
        new: Some(pin()),
        password: password(),
    };
    a.ask(set).await.unwrap();
    b.until("the PIN is known", |s| s.pin_set).await;
    assert_eq!(b.code(ask(Role::Main, "beta")).await, "control.locked");
    let mut human = b.client().await;
    human
        .request(&Request::Unlock { pin: pin() })
        .await
        .unwrap();
    human.request(&ask(Role::Main, "beta")).await.unwrap();
    for machine in [&a, &b] {
        let id = shown(machine, Role::Main).await.id;
        assert_eq!(machine.code(answer(id, true)).await, "control.locked");
        let cancel = Request::CancelRole { id };
        assert_eq!(machine.code(cancel).await, "control.locked");
    }
    let id = shown(&a, Role::Main).await.id;
    a.ask(answer(id, false)).await.unwrap();
    nothing_asked(&[&a, &b]).await;
    page_of(&a).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guest_has_no_part_in_the_roles_of_the_owner() {
    let (a, b, c) = super::humans::office().await;
    turn(&a, true).await;
    b.until("the page is known", |s| s.roles.page_url.is_some())
        .await;
    for (machine, to) in [(&a, "gamma"), (&c, "alpha")] {
        for role in [Role::Main, Role::Lead] {
            assert_eq!(machine.code(ask(role, to)).await, "role.not_yours");
        }
    }
    assert_eq!(c.code(ask(Role::Lead, "gamma")).await, "role.not_yours");
    // They do not hear of one, and cannot answer it.
    b.ask(ask(Role::Lead, "beta")).await.unwrap();
    let id = shown(&a, Role::Lead).await.id;
    a_while().await;
    assert!(c.status().await.role_requests.is_empty());
    for allow in [true, false] {
        assert_eq!(c.code(answer(id, allow)).await, "role.unknown");
    }
    shown(&a, Role::Lead).await;
}

/// The founder of a room can be one that was never updated.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_with_an_old_version_can_neither_give_nor_get_a_role() {
    let [a, mut b] = with_page().await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let away = a.code(ask(Role::Main, "beta")).await;
    assert_eq!(away, "role.receiver_away");
    // The first one cannot say anything about itself. 0.2.1 can, but nothing
    // about roles.
    for newest in [FACTS_PROTOCOL - 1, WORK_PROTOCOL - 1] {
        let raw = Raw::instead_of(&b);
        let peer = raw.find(&a).await;
        let (mut send, _receive) = hello_as(&peer, Greeting { oldest: 1, newest }).await;
        if newest >= FACTS_PROTOCOL {
            say_old_facts(&mut send).await;
            // Not what the real beta said before.
            let is_old = |facts: &murmur_proto::Facts| facts.version == "0.2.1";
            let said = |s: &Status| {
                let mut all = s.machines.iter().filter_map(|m| m.facts.as_ref());
                all.any(is_old)
            };
            a.until("its version", said).await;
        }
        a.until("both online", all_online(2)).await;
        for role in [Role::Main, Role::Lead] {
            assert_eq!(a.code(ask(role, "beta")).await, "role.outdated", "{newest}");
        }
        assert!(a.status().await.role_requests.is_empty());
        peer.connection.close(0_u32.into(), b"");
        a.until("beta offline", |s| !all_online(2)(s)).await;
    }
}
