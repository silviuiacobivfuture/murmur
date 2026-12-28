//! Which machine serves the page, with whole daemons that come and go.

use std::time::Duration;

use murmur_proto::{Holding, RoleFacts, Status};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use crate::common::{
    raw::{Raw, hello_as},
    *,
};
use murmur_client::Client;
use murmur_daemon::Timing;
use murmur_proto::{Greeting, Request, Secret, WORK_PROTOCOL};

/// Long enough that a busy computer does not look like a sleeping one.
fn quick() -> Timing {
    Timing {
        look: Duration::from_millis(300),
        missing: Duration::from_secs(3),
        own_net: Duration::from_secs(1),
        calm: Duration::from_secs(2),
        ..Timing::default()
    }
}

/// Machines of one Human, named `alpha`, `beta` and `gamma`.
async fn machines<const N: usize>() -> [Machine; N] {
    let addresses = Addresses::default();
    let mut all = Vec::new();
    for name in ["alpha", "beta", "gamma"].into_iter().take(N) {
        let machine = Machine::start_timed(&addresses, quick()).await;
        match all.is_empty() {
            true => machine.create(name).await,
            false => _ = machine.join(name, PASSWORD).await.unwrap(),
        }
        all.push(machine);
    }
    for machine in &all {
        machine.until("all online", all_online(N)).await;
    }
    all.try_into().ok().unwrap()
}

async fn turn(machine: &Machine, enabled: bool) {
    machine.ask(Request::SetWeb { enabled }).await.unwrap();
}

/// What a machine says about its main one: name, state, and who stands in.
fn main(status: &Status) -> (String, Holding, Option<String>) {
    let main = status.roles.main.clone().unwrap();
    let standing_in = main.standing_in.map(|name| name.to_string());
    (main.machine.to_string(), main.state, standing_in)
}

fn is(name: &str, state: Holding, other: Option<&str>) -> impl Fn(&Status) -> bool {
    let wanted = (name.to_owned(), state, other.map(ToOwned::to_owned));
    move |status| status.roles.main.is_some() && main(status) == wanted
}

/// The part of a machine in the roles, as `seen_by` knows it.
async fn facts(seen_by: &Machine, name: &str) -> RoleFacts {
    let status = seen_by.status().await;
    let mut machines = status.machines.into_iter();
    let found = machines.find(|machine| machine.name.as_str() == name);
    found.unwrap().facts.unwrap().roles.unwrap_or_default()
}

fn host(url: &str) -> String {
    url["http://".len()..].trim_end_matches('/').to_owned()
}

async fn page_of(machine: &Machine) -> String {
    let status = machine.until("page on", |s| s.web.is_some()).await;
    host(&status.web.unwrap())
}

/// What a browser gets there.
async fn open(host: &str, path: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(host).await?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await?;
    Ok(answer)
}

async fn until_signpost(host: &str, to: &str) -> String {
    let search = async {
        loop {
            if let Ok(page) = open(host, "/").await
                && page.contains(&format!("The page is on {to} now"))
            {
                return page;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let found = tokio::time::timeout(PATIENCE, search).await;
    found.unwrap_or_else(|_| panic!("no signpost to {to}"))
}

/// The page is on in `alpha`, and everybody knows.
async fn with_page<const N: usize>() -> [Machine; N] {
    let all = machines::<N>().await;
    turn(&all[0], true).await;
    for machine in &all {
        let known = |s: &Status| s.roles.page_url.is_some();
        machine.until("the page is known", known).await;
        machine
            .until("alpha is main", is("alpha", Holding::Here, None))
            .await;
    }
    all
}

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
        assert_eq!(other.code(Request::PairPhone).await, "main.elsewhere");
    }
    // By name, whatever the keys say.
    let order = vec!["beta".parse().unwrap(), "gamma".parse().unwrap()];
    c.ask(Request::SetMainOrder { order }).await.unwrap();
    let ordered = |s: &Status| s.roles.order[0].as_str() == "beta";
    for machine in [&a, &b, &c] {
        machine.until("the order is known", ordered).await;
    }

    a.stop().await;
    let lost = tokio::time::Instant::now();
    b.until("missing", is("alpha", Holding::Missing, None))
        .await;
    let second = page_of(&b).await;
    assert!(lost.elapsed() > Duration::from_secs(2), "too soon");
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
    assert!(facts(&c, "alpha").await.serving);
}

/// With only two, nobody else can say that the main machine is gone.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_machines_the_other_one_stands_in() {
    let [mut a, mut b] = with_page().await;
    a.stop().await;
    page_of(&b).await;
    // It goes on after its own restart.
    b.stop().await;
    b.resume().await;
    page_of(&b).await;
    b.until("still", is("alpha", Holding::Replaced, Some("beta")))
        .await;
    a.resume().await;
    a.until("it waits", is("alpha", Holding::Returning, Some("beta")))
        .await;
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
    let second = page_of(&b).await;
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
    assert!(facts(&a, "alpha").await.serving);
    assert!(facts(&b, "beta").await.serving);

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
    let second = page_of(&b).await;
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

/// Nobody asked for a page, so there is none, whatever happens.
#[tokio::test(flavor = "multi_thread")]
async fn no_page_appears_where_nobody_wanted_one() {
    let [mut a, b] = machines().await;
    let known = is("alpha", Holding::Here, None);
    let status = b.until("the founder is main", known).await;
    assert!(!status.roles.main.unwrap().is_chosen);
    a.stop().await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let status = b.status().await;
    assert_eq!((status.web, status.roles.page_url), (None, None));
    let main = status.roles.main.unwrap();
    assert_eq!((main.state, main.standing_in), (Holding::Missing, None));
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
    let change = format!(r#"s/\\"Online\\":[a-z]*/\\"Online\\":{is_online}/"#);
    let program = machine.folder.path().join("tailscale");
    let mut sed = std::process::Command::new("sed");
    let done = sed.args(["-i", &change]).arg(program).status().unwrap();
    assert!(done.success());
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
    let page = page_of(first).await;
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

/// As an older version leaves it: the page is on, and nobody chose a machine.
async fn update_from_old(machine: &mut Machine, phones: &[&str]) {
    machine.stop().await;
    let data = machine.folder.path().join("data");
    std::fs::write(data.join("page.json"), "true").unwrap();
    let phone = |name: &&str| {
        let hash = vec![name.len() as u8; 32];
        serde_json::json!({ "name": name, "token_hash": hash, "paired": 1 })
    };
    let phones: Vec<_> = phones.iter().map(phone).collect();
    std::fs::write(
        data.join("phones.json"),
        serde_json::to_vec(&phones).unwrap(),
    )
    .unwrap();
    machine.resume().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_keeps_the_page_where_it_is_on() {
    let [a, mut b] = machines().await;
    update_from_old(&mut b, &["pixel"]).await;
    // At once, and not only when it is clear who is the main machine.
    page_of(&b).await;
    let chosen = |s: &Status| s.roles.main.as_ref().is_some_and(|main| main.is_chosen);
    for machine in [&a, &b] {
        let status = machine.until("beta is noted", chosen).await;
        assert_eq!(main(&status).0, "beta", "alpha founded the session");
    }
    assert_eq!(a.status().await.web, None);
    assert_eq!(b.status().await.phones.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn of_several_pages_the_one_with_phones_stays_after_an_update() {
    let [mut a, mut b] = machines().await;
    a.stop().await;
    update_from_old(&mut b, &["pixel"]).await;
    let second = page_of(&b).await;
    a.resume().await;
    update_from_old(&mut a, &[]).await;
    let first = page_of(&a).await;
    let beta = is("beta", Holding::Here, None);
    a.until("beta is main", &beta).await;
    a.until("one page", |s| s.web.is_none()).await;
    until_signpost(&first, "beta").await;
    assert_eq!(page_of(&b).await, second);
    // A restart does not bring the old page back.
    a.stop().await;
    a.resume().await;
    a.until("beta is main", &beta).await;
    a.until("no page here", |s| s.web.is_none()).await;
}

/// It may have a page with phones of which it cannot tell.
#[tokio::test(flavor = "multi_thread")]
async fn with_an_old_version_around_every_page_stays() {
    let [mut a, mut b] = machines().await;
    a.stop().await;
    let raw = Raw::instead_of(&a);
    update_from_old(&mut b, &["pixel"]).await;
    let address = b.addresses.lock().unwrap().last().copied().unwrap();
    let peer = raw.connect(&b, address).await;
    let newest = WORK_PROTOCOL - 1;
    let _streams = hello_as(&peer, Greeting { oldest: 1, newest }).await;
    b.until("both online", all_online(2)).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let status = b.status().await;
    assert!(status.web.is_some());
    assert!(!status.roles.main.unwrap().is_chosen);
    assert!(status.roles.order.is_empty(), "an old one cannot stand in");
    // Once it is chosen, the old version changes nothing.
    turn(&b, true).await;
    let main = b.status().await.roles.main.unwrap();
    assert_eq!((main.machine.as_str(), main.is_chosen), ("beta", true));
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
    assert_eq!(last.roles.home.unwrap().machine.as_str(), "beta");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_of_a_guest_is_their_own() {
    let (a, b, c) = super::humans::office().await;
    turn(&a, true).await;
    b.until("the page is known", |s| s.roles.page_url.is_some())
        .await;
    let status = c.status().await;
    let main = status.roles.main.unwrap();
    assert_eq!((main.machine.as_str(), main.is_chosen), ("gamma", false));
    assert_eq!((status.roles.page_url, status.roles.home), (None, None));
    let order = vec!["alpha".parse().unwrap()];
    let refused = c.code(Request::SetMainOrder { order }).await;
    assert_eq!(refused, "role.not_yours");
    turn(&c, true).await;
    page_of(&c).await;
    let status = a.status().await;
    assert_eq!(status.roles.main.unwrap().machine.as_str(), "alpha");
    assert_eq!(status.roles.order.len(), 1, "not the guest's machine");
}

#[tokio::test(flavor = "multi_thread")]
async fn while_the_home_is_away_the_main_machine_stands_in() {
    let [mut a, b, c] = with_page().await;
    let home = |s: &Status| {
        let home = s.roles.home.clone().unwrap();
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

/// One page for all of them, in the session where it was turned on.
#[tokio::test(flavor = "multi_thread")]
async fn two_sessions_have_one_page() {
    let [mut a, b] = with_page().await;
    let another = Request::CreateSession {
        session: "office".parse().unwrap(),
        machine: "beta".parse().unwrap(),
        password: Secret("staple battery horse".into()),
        another: true,
    };
    b.ask(another).await.unwrap();
    let mut office: Client = b.client().await;
    let session = "office".into();
    office.request(&Request::Select { session }).await.unwrap();
    let seen = async |office: &mut Client| match office.request(&Request::Status).await {
        Ok(murmur_proto::Reply::Status(status)) => status,
        other => panic!("unexpected {other:?}"),
    };
    let status = seen(&mut office).await;
    assert_eq!(status.roles.main.unwrap().machine.as_str(), "alpha");
    let home = status.roles.home;
    assert!(home.is_none_or(|home| home.machine.as_str() == "beta"));
    // Turning it on there is about the same page.
    let on = Request::SetWeb { enabled: true };
    office.request(&on).await.unwrap();
    assert_eq!(b.status().await.web, None);
    a.stop().await;
    page_of(&b).await;
    let status = seen(&mut office).await;
    let main = status.roles.main.unwrap();
    assert_eq!(main.standing_in.unwrap().as_str(), "beta");
    assert_eq!(status.roles.home.unwrap().machine.as_str(), "beta");
}
