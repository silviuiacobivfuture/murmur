//! Which machine serves the page, with whole daemons that come and go.

use std::time::Duration;

use murmur_proto::{Holding, Request, Status};

use crate::common::{liar::Liar, pages::*, *};

#[tokio::test(flavor = "multi_thread")]
async fn the_second_machine_stands_in_and_the_main_one_does_not_just_take_it_back() {
    let [mut a, b, c] = with_page().await;
    let first = page_of(&a).await;
    assert_eq!(page_of(&a).await, first);
    for other in [&b, &c] {
        let status = other.status().await;
        assert_eq!(status.web, None, "only the main machine serves it");
        assert_eq!(host(&status.roles.page_url.unwrap()), first);
        let order: Vec<_> = status.roles.order.iter().map(|l| l.as_str()).collect();
        assert_eq!(order.len(), 2);
    }
    // By name, whatever the keys say.
    let order = vec!["beta".parse().unwrap(), "gamma".parse().unwrap()];
    c.ask(Request::SetMainOrder { order }).await.unwrap();
    let ordered = |s: &Status| s.roles.order[0].as_str() == "beta";
    for machine in [&a, &b, &c] {
        machine.until("the order is known", ordered).await;
    }

    // The others lose it while it ends, which can take a while.
    let lost = tokio::time::Instant::now();
    a.stop().await;
    b.until("missing", is("alpha", Holding::Missing, None))
        .await;
    let second = page_of(&b).await;
    assert!(lost.elapsed() >= quick().missing, "too soon");
    for machine in [&b, &c] {
        let replaced = is("alpha", Holding::Replaced, Some("beta"));
        let status = machine.until("beta stands in", replaced).await;
        assert_eq!(host(&status.roles.page_url.unwrap()), second);
    }
    assert_eq!(c.status().await.web, None);

    // It comes back, and leads to the one that stands in.
    a.resume().await;
    for machine in [&a, &b, &c] {
        let returning = is("alpha", Holding::Returning, Some("beta"));
        machine.until("alpha waits", returning).await;
    }
    a.until("no page here", |s| s.web.is_none()).await;
    // Longer than it takes to ask, and nobody answers.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(page_of(&b).await, second);
    assert_eq!(a.status().await.web, None);

    // Whoever stands in goes away in turn.
    let mut b = b;
    b.stop().await;
    page_of(&a).await;
    c.until("alpha serves", is("alpha", Holding::Here, None))
        .await;
    until_serving(&c, "alpha").await;
}

/// With only two, nobody else can say that the main machine is gone.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_machines_the_other_one_stands_in() {
    let [mut a, mut b] = with_page().await;
    a.stop().await;
    stands_in(&b, "beta").await;
    // It goes on after its own restart.
    b.stop().await;
    b.resume().await;
    stands_in(&b, "beta").await;
    b.until("still", is("alpha", Holding::Replaced, Some("beta")))
        .await;
    a.resume().await;
    a.until("it waits", is("alpha", Holding::Returning, Some("beta")))
        .await;
}

/// A machine that was away for long gets all that it missed first, and hears only
/// then who serves the page. Until then it must not take it back.
#[tokio::test(flavor = "multi_thread")]
async fn a_stand_in_that_is_slow_to_say_so_keeps_the_page() {
    let [mut a, mut b] = with_page().await;
    a.stop().await;
    stands_in(&b, "beta").await;
    let says = facts(&b, "beta").await;
    b.stop().await;
    a.resume().await;
    let mut slow = Liar::instead_of(&b, &a).await;
    a.until("both online", all_online(2)).await;
    tokio::time::sleep(quick().look * 5).await;
    assert!(!facts(&a, "alpha").await.serving, "it cannot know yet");
    slow.pretend(says).await;
    a.until("it waits", is("alpha", Holding::Returning, Some("beta")))
        .await;
    a.until("no page here", |s| s.web.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_short_restart_moves_nothing() {
    let [mut a, b] = with_page().await;
    let mut updates = b.client().await;
    updates.request(&Request::Subscribe).await.unwrap();
    for _ in 0..5 {
        a.stop().await;
        a.resume().await;
        b.until("alpha is back", is("alpha", Holding::Here, None))
            .await;
        assert_eq!(b.status().await.web, None);
    }
    page_of(&a).await;
    b.until("alpha says so", |s| s.roles.page_url.is_some())
        .await;
    assert!(!facts(&b, "beta").await.serving);
}

/// While a stand-in has the page, a main machine that comes and goes never
/// causes a second one.
#[tokio::test(flavor = "multi_thread")]
async fn a_main_machine_that_flaps_does_not_disturb_whoever_stands_in() {
    let [mut a, b] = with_page().await;
    a.stop().await;
    let second = stands_in(&b, "beta").await;
    for _ in 0..5 {
        a.resume().await;
        b.until("alpha waits", is("alpha", Holding::Returning, Some("beta")))
            .await;
        assert_eq!(page_of(&b).await, second);
        assert!(!facts(&b, "alpha").await.serving);
        a.stop().await;
        b.until("it is gone", is("alpha", Holding::Replaced, Some("beta")))
            .await;
    }
    assert_eq!(page_of(&b).await, second);
}

/// Neither machine was gone, so the main one keeps the page and nobody is asked.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_split_there_is_one_page_again() {
    let [mut a, mut b, mut c] = with_page().await;
    // Tests get a new address with each start. So `beta` cannot be found by the
    // others, nor find them, once each side has a list of its own.
    for machine in [&mut a, &mut b, &mut c] {
        machine.stop().await;
    }
    let (here, there) = (Addresses::default(), Addresses::default());
    b.addresses = there.clone();
    for machine in [&mut a, &mut c] {
        machine.addresses = here.clone();
        machine.resume().await;
    }
    b.resume().await;
    let first = page_of(&a).await;
    let second = page_of(&b).await;
    c.until("alpha serves", is("alpha", Holding::Here, None))
        .await;
    b.until("beta too", is("alpha", Holding::Replaced, Some("beta")))
        .await;
    until_serving(&a, "alpha").await;
    until_serving(&b, "beta").await;

    // Healed: now they find each other.
    let found = there.lock().unwrap().clone();
    here.lock().unwrap().extend(found);
    b.until("its page is gone", |s| s.web.is_none()).await;
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
        machine
            .until("one page", is("alpha", Holding::Here, None))
            .await;
    }
    assert_eq!(page_of(&a).await, first);
    let page = until_signpost(&second, "alpha").await;
    assert!(
        page.contains(&format!("href=\"http://{first}/\"")),
        "{page}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signpost_stays_where_the_page_was() {
    let [mut a, b] = with_page().await;
    let first = page_of(&a).await;
    assert!(open(&first, "/").await.unwrap().contains("/page.js"));
    a.stop().await;
    let second = stands_in(&b, "beta").await;
    a.resume().await;
    a.until("it waits", is("alpha", Holding::Returning, Some("beta")))
        .await;
    a.until("no page here", |s| s.web.is_none()).await;
    // The first look after a restart starts the page, and tests get a new port.
    let own = facts(&a, "alpha").await.page_url.unwrap();
    let page = until_signpost(&host(&own), "beta").await;
    assert!(page.contains(&format!("href=\"http://{second}/\"")));
    let status = open(&host(&own), "/api/status").await.unwrap();
    assert!(status.starts_with("HTTP/1.1 409"), "{status}");
    assert!(status.contains("main.elsewhere"));
    // Nothing is left of either once the Human turns it off, on any machine.
    turn(&b, false).await;
    assert_eq!(b.status().await.web, None);
    a.until("no page", |s| s.roles.page_url.is_none()).await;
    let closed = async {
        while open(&host(&own), "/").await.is_ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, closed).await.unwrap();
    // Also after a restart, and for longer than it takes to stand in.
    a.stop().await;
    a.resume().await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    for machine in [&a, &b] {
        assert_eq!(machine.status().await.web, None);
    }
    // Turned on again on the other machine, it is where it was chosen to be.
    turn(&b, true).await;
    page_of(&a).await;
    assert_eq!(b.status().await.web, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_main_machine_whose_page_cannot_start_is_replaced() {
    let [mut a, b] = with_page().await;
    a.stop().await;
    // Where files for phones pass through, there is something else now.
    let data = a.folder.path().join("data");
    std::fs::remove_dir_all(data.join("downloads")).unwrap();
    std::fs::write(data.join("downloads"), "x").unwrap();
    a.resume().await;
    a.until("both online", all_online(2)).await;
    page_of(&b).await;
    a.until("it knows", |s| {
        let main = s.roles.main.as_ref();
        main.is_some_and(|main| main.standing_in.is_some())
    })
    .await;
    assert_eq!(a.status().await.web, None);
}

/// It could reach nobody, so it cannot tell who is gone.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_without_a_network_does_not_stand_in() {
    let addresses = Addresses::default();
    let mut all = Vec::new();
    for _ in 0..2 {
        let mut machine = Machine::start_on(&addresses, super::nets::install).await;
        machine.stop().await;
        machine.timing = quick();
        machine.resume().await;
        all.push(machine);
    }
    let [mut a, b]: [Machine; 2] = all.try_into().ok().unwrap();
    a.create("alpha").await;
    b.join("beta", PASSWORD).await.unwrap();
    for machine in [&a, &b] {
        machine.until("both online", all_online(2)).await;
    }
    turn(&a, true).await;
    b.until("the page is known", |s| s.roles.page_url.is_some())
        .await;
    online(&b, false);
    a.stop().await;
    b.until("it cannot tell", is("alpha", Holding::Unknown, None))
        .await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(b.status().await.web, None);
    online(&b, true);
    page_of(&b).await;
}

/// What the stand-in for Tailscale says about its own machine.
#[cfg(unix)]
fn online(machine: &Machine, is_online: bool) {
    let offline = machine.folder.path().join("offline");
    let done = match is_online {
        true => std::fs::remove_file(offline),
        false => std::fs::write(offline, ""),
    };
    done.unwrap();
}

/// Otherwise the role would move without the Human having said so.
#[tokio::test(flavor = "multi_thread")]
async fn another_order_does_not_give_the_page_back() {
    let [mut a, b, c] = with_page().await;
    a.stop().await;
    c.until("somebody stands in", |s| main(s).2.is_some()).await;
    let name = main(&c.status().await).2.unwrap();
    let (first, other) = match name.as_str() {
        "beta" => (&b, "gamma"),
        _ => (&c, "beta"),
    };
    let page = stands_in(first, &name).await;
    a.resume().await;
    a.until("it waits", is("alpha", Holding::Returning, Some(&name)))
        .await;
    let order = vec![other.parse().unwrap()];
    a.ask(Request::SetMainOrder { order }).await.unwrap();
    for machine in [&a, &b, &c] {
        machine
            .until("the order is known", |s| s.roles.order[0].as_str() == other)
            .await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(page_of(first).await, page);
    assert_eq!(a.status().await.web, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_main_machine_that_leaves_is_followed_by_the_next() {
    let [a, b, c] = with_page().await;
    let order = vec!["gamma".parse().unwrap()];
    a.ask(Request::SetMainOrder { order }).await.unwrap();
    b.until("gamma is next", |s| s.roles.order[0].as_str() == "gamma")
        .await;
    a.ask(Request::Leave).await.unwrap();
    page_of(&c).await;
    for machine in [&b, &c] {
        let next = is("gamma", Holding::Here, None);
        let status = machine.until("gamma follows", next).await;
        assert!(
            !status.roles.main.unwrap().is_chosen,
            "the Human must choose"
        );
    }
    a.until_left().await;
    assert_eq!(a.status().await.web, None);
    // The last one is main and home.
    c.ask(Request::Leave).await.unwrap();
    page_of(&b).await;
    let last = b.until("alone", is("beta", Holding::Here, None)).await;
    assert_eq!(last.roles.lead_on.unwrap().machine.as_str(), "beta");
}

#[tokio::test(flavor = "multi_thread")]
async fn while_the_home_is_away_the_main_machine_stands_in() {
    let [mut a, b, c] = with_page().await;
    let home = |s: &Status| {
        let home = s.roles.lead_on.clone().unwrap();
        let other = home.standing_in.map(|name| name.to_string());
        (home.machine.to_string(), home.state, other)
    };
    assert_eq!(
        home(&b.status().await),
        ("alpha".into(), Holding::Here, None)
    );
    a.stop().await;
    for machine in [&b, &c] {
        let status = machine
            .until("replaced", |s| home(s).1 == Holding::Replaced)
            .await;
        let main = main(&machine.until("page", |s| main(s).2.is_some()).await).2;
        assert!(main.is_some() && home(&status).2.is_some());
        let same = |s: &Status| home(s).2 == main;
        machine.until("the same machine", same).await;
    }
}
