//! The update from a version in which one machine alone had the page: nothing moves on that
//! day, and no machine and no phone is left out.

use std::time::Duration;

use murmur_proto::{Event, LogRecord, Request, Role, Status};

use crate::common::{
    pages::*,
    phone::Browser,
    raw::{Raw, set},
    thief::Thief,
    *,
};

/// Makes a machine whose daemon has stopped forget what 0.9 keeps about the page, as if it
/// were updated only now.
fn forget(machine: &mut Machine) {
    for as_own in [false, true] {
        machine.as_own = as_own;
        set(machine, "page_choice", &(0_u64, String::new()));
        set(machine, "page_serves", &(0_u64, false));
        set(machine, "page_told_of_roles", &(0_u64, false));
    }
    machine.as_own = false;
}

/// The third machine writes what an older version left in the log, and then is gone.
async fn from_before<const N: usize>(
    old: impl Fn(&Machine, &Machine) -> [Event; N],
) -> [Machine; 2] {
    let [mut a, mut b, mut c] = with_page().await;
    b.stop().await;
    let mut thief = Thief::takes(&mut c, &a).await;
    thief.writes(&c, &a, &old(&a, &b)).await;
    drop(thief);
    a.stop().await;
    forget(&mut a);
    forget(&mut b);
    [a, b]
}

fn main(machine: &Machine, page: bool) -> Event {
    Event::Main {
        page,
        main: Raw::id_of(machine),
        order: Vec::new(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_machine_that_had_the_page_goes_on_with_it() {
    let [mut a, mut b] = from_before(|_, b| [main(b, true)]).await;
    a.resume().await;
    b.resume().await;
    until_served(&[&a, &b], "beta").await;
    let info = a.status().await.roles.page.unwrap();
    assert_eq!(info.picked.unwrap().as_str(), "beta");
    // Nobody says any more that there is one machine for it.
    let status = a.status().await;
    assert!(status.roles.main.is_none() && status.role_requests.is_empty());
}

/// It is off on the day of the update, or for ever.
#[tokio::test(flavor = "multi_thread")]
async fn while_that_machine_is_off_another_one_serves_until_it_is_back() {
    let [mut a, mut b] = from_before(|_, b| [main(b, true)]).await;
    a.resume().await;
    until_served(&[&a], "alpha").await;
    let phone = Browser::pair(&a, "pixel").await;
    assert_eq!(phone.status().await, 200);
    tokio::time::sleep(quick().page_steady).await;
    until_served(&[&a], "alpha").await;
    b.resume().await;
    until_served(&[&a, &b], "beta").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_was_off_stays_off() {
    let [mut a, mut b] = from_before(|a, _| [main(a, false)]).await;
    a.resume().await;
    b.resume().await;
    for machine in [&a, &b] {
        machine
            .until("both online", |s| {
                s.machines.iter().filter(|m| m.online).count() == 2
            })
            .await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    for machine in [&a, &b] {
        let status = machine.status().await;
        assert_eq!((status.web, status.roles.page_url), (None, None));
    }
}

fn told(machine: &Machine) -> usize {
    let log = machine.folder.path().join("data/log/log.jsonl");
    let text = std::fs::read_to_string(log).unwrap();
    let records = text
        .lines()
        .filter_map(|line| serde_json::from_str::<LogRecord>(line).ok());
    records.filter(|one| one.code == "role.gone").count()
}

/// The Human hears once that the question is over, and why.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_request_to_move_the_page_is_closed() {
    let [mut a, _b] = from_before(|a, b| {
        let asked = Event::RoleAsked {
            role: Role::Main,
            holder: Raw::id_of(a),
            to: Raw::id_of(b),
        };
        [main(a, true), asked]
    })
    .await;
    a.resume().await;
    until_served(&[&a], "alpha").await;
    a.stop().await;
    assert_eq!(told(&a), 1);
    a.resume().await;
    until_served(&[&a], "alpha").await;
    assert!(a.status().await.role_requests.is_empty());
    a.stop().await;
    assert_eq!(told(&a), 1, "only once");
}

/// Phones had a list on the machine with the page, without an ID.
#[tokio::test(flavor = "multi_thread")]
async fn phones_from_before_stay_signed_in() {
    let [mut a, mut b] = from_before(|a, _| [main(a, true)]).await;
    let token = "ab".repeat(32);
    let hash = blake3::hash(token.as_bytes());
    let old = serde_json::json!([{ "name": "ann", "token_hash": hash.as_bytes(), "paired": 1 }]);
    let list = a.folder.path().join("data").join("phones.json");
    std::fs::write(list, old.to_string()).unwrap();
    a.resume().await;
    b.resume().await;
    until_served(&[&a, &b], "alpha").await;
    let phone = Browser::with_token(&page_of(&a).await, &token);
    assert_eq!(phone.status().await, 200);
    let knows = |s: &Status| s.phones.iter().any(|name| name.as_str() == "ann");
    b.until("all machines know it", knows).await;
    // It goes along as any other one.
    let pass = phone.until_pass_for("beta").await;
    move_to(&a, Some("beta")).await;
    until_served(&[&a, &b], "beta").await;
    assert_eq!(Browser::enter(&pass).await.unwrap().status().await, 200);
}

/// Programs from before know only the old requests. They are told what to do now.
#[tokio::test(flavor = "multi_thread")]
async fn old_requests_change_nothing_and_say_what_to_do() {
    let [a, b] = with_page().await;
    let to = "beta".parse().unwrap();
    let ask = Request::AskRole {
        role: Role::Main,
        to,
    };
    let order = Request::SetMainOrder { order: Vec::new() };
    for request in [ask, order] {
        assert_eq!(a.code(request).await, "role.gone");
    }
    assert_eq!(a.code(Request::PairPhone).await, "web.no_codes");
    until_served(&[&a, &b], "alpha").await;
}
