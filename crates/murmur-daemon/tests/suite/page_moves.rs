//! Which machine serves the page, with whole daemons that come and go. What one machine
//! decides alone is tested in `src/page/rule_tests.rs`.

use std::time::Duration;

use murmur_proto::{PageAsk, Request, Secret, Status};

use crate::common::{pages::*, phone::Browser, raw::forget_addresses, *};

fn never(name: &str, never: bool) -> Request {
    let machine = name.parse().unwrap();
    Request::Page(PageAsk::Never { machine, never })
}

/// The address of a machine, also of one that only leads to the page.
async fn address_of(seen_by: &Machine, name: &str) -> String {
    let url = |status: &Status| {
        let page = status.roles.page.clone()?;
        let mut machines = page.machines.into_iter();
        machines.find(|one| one.name.as_str() == name)?.url
    };
    let status = seen_by.until("its address", |s| url(s).is_some()).await;
    host(&url(&status).unwrap())
}

/// The first machine of a new room has the page at once, and still lets nobody in who did
/// not sign in.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_room_has_a_page_from_the_start() {
    let addresses = Addresses::default();
    let a = Machine::start_timed(&addresses, quick()).await;
    assert_eq!(a.status().await.web, None, "not before there is a room");
    a.create("alpha").await;
    // Setup tells it right after this.
    let page = host(&a.status().await.web.unwrap());
    let refused = open(&page, "/api/status").await.unwrap();
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
    // The next one that joins leaves it where it is, and leads there.
    let b = Machine::start_timed(&addresses, quick()).await;
    b.join("beta", PASSWORD).await.unwrap();
    until_served(&[&a, &b], "alpha").await;
    assert_eq!(b.status().await.web, None);
    until_signpost(&address_of(&b, "beta").await, "alpha").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn when_it_is_gone_another_one_serves_within_seconds_and_keeps_the_page() {
    let [mut a, b, c] = with_page().await;
    let first = page_of(&a).await;
    a.stop().await;
    let gone = tokio::time::Instant::now();
    let served = |s: &Status| serves(s).is_some_and(|name| name != "alpha");
    let status = b.until("another one serves", served).await;
    assert!(gone.elapsed() < Duration::from_secs(20), "{gone:?}");
    let next = serves(&status).unwrap().to_owned();
    until_served(&[&b, &c], &next).await;
    let (here, other) = match next.as_str() {
        "beta" => (&b, &c),
        _ => (&c, &b),
    };
    let second = page_of(here).await;
    assert_eq!(other.status().await.web, None, "only one serves");
    until_signpost(&address_of(&b, other_name(&next)).await, &next).await;

    // Nobody picked alpha, so it only leads there when it is back.
    a.resume().await;
    until_served(&[&a, &b, &c], &next).await;
    tokio::time::sleep(quick().page_steady * 2).await;
    until_served(&[&a, &b, &c], &next).await;
    assert_eq!(page_of(here).await, second);
    assert_ne!(first, second);
}

fn other_name(name: &str) -> &'static str {
    match name {
        "beta" => "gamma",
        _ => "beta",
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_was_picked_gets_the_page_and_gets_it_back() {
    let [a, mut b] = with_page().await;
    let first = page_of(&a).await;
    move_to(&a, Some("beta")).await;
    until_served(&[&a, &b], "beta").await;
    page_of(&b).await;
    a.until("no page here", |s| s.web.is_none()).await;
    until_signpost(&first, "beta").await;

    b.stop().await;
    until_served(&[&a], "alpha").await;
    let info = a.status().await.roles.page.unwrap();
    assert_eq!(info.picked.unwrap().as_str(), "beta", "it is still picked");
    b.resume().await;
    until_served(&[&a, &b], "beta").await;

    // From now on murmur picks, and that alone moves nothing.
    move_to(&b, None).await;
    a.until("nobody is picked", |s| {
        s.roles
            .page
            .as_ref()
            .is_some_and(|page| page.picked.is_none())
    })
    .await;
    tokio::time::sleep(quick().page_steady).await;
    until_served(&[&a, &b], "beta").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_goes_to_no_machine_that_is_away_or_unknown() {
    let [a, mut b] = with_page().await;
    b.stop().await;
    a.until("beta is away", |s| !all_online(2)(s)).await;
    let to = |name: &str| {
        let to = Some(name.parse().unwrap());
        Request::Page(PageAsk::Move { to })
    };
    assert_eq!(a.code(to("beta")).await, "page.away");
    assert_eq!(a.code(to("nobody")).await, "machine.unknown");
    until_served(&[&a], "alpha").await;
}

/// The Human excluded a machine, and the last one that may serve is off.
#[tokio::test(flavor = "multi_thread")]
async fn no_machine_may_serve_and_the_page_says_why() {
    let [mut a, b] = with_page().await;
    a.ask(never("beta", true)).await.unwrap();
    assert_eq!(a.code(never("alpha", true)).await, "page.last_one");
    b.until("it is excluded", |s| {
        let page = s.roles.page.as_ref();
        page.is_some_and(|page| page.machines.iter().any(|one| one.never))
    })
    .await;
    let address = address_of(&b, "beta").await;
    a.stop().await;
    let status = b.until("nobody serves", |s| serves(s).is_none()).await;
    let why = status.roles.page.unwrap().nobody().unwrap();
    assert_eq!(why, "No machine that may serve the page is on.");
    tokio::time::sleep(quick().page_gone * 3).await;
    assert_eq!(b.status().await.web, None);
    let page = open(&address, "/").await.unwrap();
    assert!(page.contains(why), "{page}");
    assert!(page.contains("http-equiv=\"refresh\" content=\"3\""));

    b.ask(never("beta", false)).await.unwrap();
    until_served(&[&b], "beta").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_single_machine_serves_at_once_after_a_restart() {
    let [mut a] = with_page().await;
    a.stop().await;
    a.resume().await;
    let begun = tokio::time::Instant::now();
    page_of(&a).await;
    assert!(begun.elapsed() < Duration::from_secs(10));
    until_served(&[&a], "alpha").await;
}

/// Both sides of a split serve the page. Once they meet, one goes on, and nobody has to do
/// anything.
#[tokio::test(flavor = "multi_thread")]
async fn two_that_serve_after_a_split_become_one() {
    let [mut a, mut b] = with_page().await;
    for machine in [&mut a, &mut b] {
        machine.stop().await;
        forget_addresses(machine);
    }
    let (here, there) = (Addresses::default(), Addresses::default());
    a.addresses = here.clone();
    b.addresses = there.clone();
    a.resume().await;
    b.resume().await;
    until_served(&[&a], "alpha").await;
    until_served(&[&b], "beta").await;
    let found = there.lock().unwrap().clone();
    here.lock().unwrap().extend(found);
    for machine in [&a, &b] {
        machine.until("they meet", all_online(2)).await;
    }
    let agree = async {
        loop {
            let (one, other) = (a.status().await, b.status().await);
            let pages = usize::from(one.web.is_some()) + usize::from(other.web.is_some());
            if pages == 1 && serves(&one).is_some() && serves(&one) == serves(&other) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(PATIENCE, agree).await.unwrap();
}

/// Whoever turned it off keeps it off, on every machine and in every room.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_was_turned_off_never_comes_back_by_itself() {
    let [mut a, b] = with_page().await;
    turn(&b, false).await;
    a.until("it is off", |s| s.web.is_none()).await;
    a.stop().await;
    a.resume().await;
    for machine in [&a, &b] {
        machine.ask(Request::Leave).await.unwrap();
        machine.until_left().await;
    }
    a.create("alpha").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let status = a.status().await;
    assert_eq!((status.web, status.roles.page_url), (None, None));
    // Only the Human can change that.
    turn(&a, true).await;
    page_of(&a).await;
}

/// The phone has the page open while it moves, and goes along without the password.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_page_goes_along() {
    let [a, b] = with_page().await;
    let phone = Browser::pair(&a, "pixel").await;
    let pass = phone.until_pass_for("beta").await;
    move_to(&a, Some("beta")).await;
    until_served(&[&a, &b], "beta").await;
    assert_eq!(phone.status().await, 409, "it is told where the page is");
    let (_, moved) = phone.post("/api/web", r#"{"ask":"end_all"}"#).await;
    assert!(moved.contains("page.elsewhere"), "{moved}");
    assert!(moved.contains(&page_of(&b).await), "{moved}");
    let there = Browser::enter(&pass).await.unwrap();
    assert_eq!(there.status().await, 200);
}

/// The page may not go with somebody who took a machine and has no PIN, and a command of
/// an agent moves nothing.
#[tokio::test(flavor = "multi_thread")]
async fn moving_the_page_takes_the_human() {
    use murmur_client::place::Place;
    let [a, b] = with_page().await;
    let to = Some("beta".parse().unwrap());
    let ask = Request::Page(PageAsk::Move { to });
    *a.place.lock().unwrap() = Place::Agent;
    let refused = a.client().await.request(&ask).await;
    assert!(refused.is_err(), "{refused:?}");
    *a.place.lock().unwrap() = Place::Terminal("tests".into());
    a.set_pin(None, Some("4711")).await;
    assert_eq!(a.code(ask.clone()).await, "control.locked");
    until_served(&[&a, &b], "alpha").await;
    a.unlocked("4711").await.request(&ask).await.unwrap();
    until_served(&[&a, &b], "beta").await;
}

/// Agents work with the machines of a guest, but the page never goes there, and neither
/// does anything about it.
#[tokio::test(flavor = "multi_thread")]
async fn the_machine_of_a_guest_never_serves_it_and_hears_nothing_of_it() {
    let (mut a, mut b, c) = super::humans::office().await;
    a.timing = quick();
    b.timing = quick();
    turn(&a, true).await;
    let status = a
        .until("both own ones", |s| {
            let page = s.roles.page.as_ref();
            page.is_some_and(|page| page.machines.len() == 2)
        })
        .await;
    let page = status.roles.page.unwrap();
    assert!(page.machines.iter().all(|one| one.name.as_str() != "gamma"));
    let to = Some("gamma".parse().unwrap());
    let refused = a.code(Request::Page(PageAsk::Move { to })).await;
    assert!(
        ["machine.not_yours", "human.not_yours", "machine.unknown"].contains(&refused.as_str()),
        "{refused}"
    );
    turn(&c, false).await;
    for machine in [&mut a, &mut b] {
        machine.stop().await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    let status = c.status().await;
    assert_eq!((status.web, status.roles.page_url), (None, None));
    let theirs = status.roles.page.unwrap_or_default();
    assert!(theirs.machines.len() <= 1, "{theirs:?}");
    for machine in &status.machines {
        let roles = machine.facts.as_ref().and_then(|facts| facts.roles.clone());
        let url = roles.and_then(|roles| roles.page_url);
        assert!(machine.is_this || url.is_none(), "{machine:?}");
    }
}

/// One page for all of them.
#[tokio::test(flavor = "multi_thread")]
async fn two_rooms_have_one_page() {
    let [a, b] = with_page().await;
    let another = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "beta".parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    b.ask(another).await.unwrap();
    let mut office = super::rooms::with(&b, "office").await;
    let Ok(murmur_proto::Reply::Status(status)) = office.request(&Request::Status).await else {
        panic!("no status");
    };
    assert_eq!(serves(&status), Some("alpha"));
    until_served(&[&a, &b], "alpha").await;
    assert_eq!(b.status().await.web, None);
}

/// With two machines, the one that took over was alone. It does not give the page back only
/// because the other one started again.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_machines_the_one_that_took_over_keeps_the_page() {
    let [mut a, b] = with_page().await;
    a.stop().await;
    until_served(&[&b], "beta").await;
    let page = page_of(&b).await;
    // Alone for long enough to be taken for one that was cut off.
    tokio::time::sleep(quick().page_gone * 2).await;
    a.resume().await;
    tokio::time::sleep(quick().page_steady * 2).await;
    until_served(&[&a, &b], "beta").await;
    until_signpost(&address_of(&a, "alpha").await, "beta").await;
    assert_eq!(page_of(&b).await, page);
}
