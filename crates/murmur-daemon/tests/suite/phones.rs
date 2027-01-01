//! Phones that get into the pages of several machines.

use std::time::Duration;

use murmur_proto::{Holding, Pass, PhoneId, Reply, Request, Secret, Status};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

use crate::common::{pages::*, phone::*, *};

const PIXEL: &str = "pixel";

/// Until the others have the passes that were just made. Nothing shows that
/// before they serve the page.
async fn arrived() {
    tokio::time::sleep(Duration::from_millis(500)).await;
}

fn has(name: &str) -> impl Fn(&Status) -> bool {
    move |status| status.phones.iter().any(|phone| phone.as_str() == name)
}

/// The phone has the page of `alpha` open when that machine dies.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_gets_into_the_stand_in_and_back_without_a_new_code() {
    let [mut a, b] = with_page().await;
    let first = Browser::pair(&a, PIXEL).await;
    b.until("both know the phone", has(PIXEL)).await;
    first.until_pass_for("beta").await;
    let passes = first.passes(&[]).await;
    let [pass] = passes.as_slice() else {
        panic!("one for each other machine: {passes:?}");
    };
    assert_eq!(pass.machine.as_str(), "beta");
    // It keeps the one it has.
    let kept = first.passes(&[&pass.mark]).await;
    assert_eq!((kept[0].code.0.as_str(), &kept[0].mark), ("", &pass.mark));

    // Nobody serves the page there yet.
    assert!(is_serving(pass).await.is_none());
    arrived().await;
    a.stop().await;
    let second = page_of(&b).await;
    assert_eq!(host(&pass.url), second, "the address was known before");
    assert_eq!(is_serving(pass).await, Some(true));
    let phone = Browser::enter(pass).await.unwrap();
    assert_eq!(phone.status().await, 200);
    assert_eq!(phone.name, PIXEL);
    assert_eq!(b.status().await.phones.len(), 1, "it is the same phone");

    // The pass is spent. The phone still learns that the page is there.
    assert_eq!(is_serving(pass).await, Some(false));
    assert_eq!(Browser::enter(pass).await.unwrap_err(), "web.bad_pass");
    // Also after a restart of that machine.
    let mut b = b;
    b.stop().await;
    b.resume().await;
    let again = Pass {
        url: format!("http://{}/", page_of(&b).await),
        ..pass.clone()
    };
    assert_eq!(Browser::enter(&again).await.unwrap_err(), "web.bad_pass");
    let phone = phone.at(&host(&again.url));
    assert_eq!(phone.status().await, 200);

    // The main machine is back, and gets the role from the Human.
    a.resume().await;
    a.until("it waits", is("alpha", Holding::Returning, Some("beta")))
        .await;
    let back = phone.until_pass_for("alpha").await;
    // Now it only leads to the other one, and still knows the phone.
    let own = host(&facts(&a, "alpha").await.page_url.unwrap());
    let post = first.at(&own);
    assert_eq!(post.status().await, 409);
    let there = post.passes(&[]).await;
    assert_eq!(there[0].machine.as_str(), "beta");
    assert!(!there[0].code.0.is_empty());
    arrived().await;
    b.stop().await;
    // In tests another program can take the port while the page comes back to it.
    let now = page_of(&a).await;
    let (post, url) = (post.at(&now), format!("http://{now}/"));
    let back = Pass { url, ..back };
    // It was paired there and keeps that cookie, whatever becomes of the pass.
    assert!(Browser::enter_with(&back, &post).await.unwrap().is_none());
    assert_eq!(post.status().await, 200);
    assert_eq!(a.status().await.phones.len(), 1);
}

/// Somebody has the old address of `beta`, and asks the real one what to say.
#[tokio::test(flavor = "multi_thread")]
async fn the_code_goes_to_nobody_who_only_passes_the_question_on() {
    let [mut a, b] = with_page().await;
    let first = Browser::pair(&a, PIXEL).await;
    let pass = first.until_pass_for("beta").await;
    arrived().await;
    a.stop().await;
    let real = page_of(&b).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let old = listener.local_addr().unwrap().to_string();
    let (to, own) = (real.clone(), old.clone());
    tokio::spawn(async move {
        loop {
            let (mut from, _) = listener.accept().await.unwrap();
            let mut asked = vec![0; 8192];
            let length = from.read(&mut asked).await.unwrap();
            let asked = String::from_utf8_lossy(&asked[..length]).replace(&own, &to);
            let mut there = TcpStream::connect(&to).await.unwrap();
            there.write_all(asked.as_bytes()).await.unwrap();
            tokio::io::copy(&mut there, &mut from).await.unwrap();
        }
    });
    // The pass is from the time when `beta` was there.
    let before = Pass {
        seal: murmur_web::seal_of(murmur_web::hash_of(&pass.mark).unwrap(), &old),
        url: format!("http://{old}/"),
        ..pass.clone()
    };
    assert_eq!(is_serving(&before).await, None);
    // At its own address it is believed.
    assert_eq!(is_serving(&pass).await, Some(true));
}

/// A pass opens one page only, and nothing else that a phone shows does.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_and_a_cookie_work_only_on_their_machine() {
    let [mut a, b, c] = with_page().await;
    let phone = Browser::pair(&a, PIXEL).await;
    phone.until_pass_for("beta").await;
    phone.until_pass_for("gamma").await;
    let passes = phone.passes(&[]).await;
    assert_eq!(passes.len(), 2);
    arrived().await;
    a.stop().await;
    let stands_in = |s: &Status| main(s).2.is_some();
    let status = b.until("somebody stands in", stands_in).await;
    let name = main(&status).2.unwrap();
    let there = if name == "beta" { &b } else { &c };
    let page = page_of(there).await;
    let own = passes.iter().find(|pass| pass.machine.as_str() == name);
    let other = passes.iter().find(|pass| pass.machine.as_str() != name);
    let mut wrong = other.unwrap().clone();
    wrong.url = format!("http://{page}/");
    assert!(is_serving(&wrong).await.is_none());
    assert_eq!(Browser::enter(&wrong).await.unwrap_err(), "web.bad_pass");
    assert_eq!(phone.at(&page).status().await, 401, "not its cookie");
    // Two devices with the same pass, for example after it was stolen.
    let own = own.unwrap();
    let (one, two) = tokio::join!(Browser::enter(own), Browser::enter(own));
    assert!(one.is_ok() != two.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_phone_is_out_everywhere() {
    let [mut a, b] = with_page().await;
    let first = Browser::pair(&a, PIXEL).await;
    let other = Browser::pair(&a, "tab").await;
    let pass = first.until_pass_for("beta").await;
    let theirs = other.until_pass_for("beta").await;
    b.until("both are known", |s| s.phones.len() == 2).await;
    arrived().await;
    a.stop().await;
    page_of(&b).await;
    let there = Browser::enter(&theirs).await.unwrap();

    // Both are lost while `alpha` is away. One of them was never here.
    for name in [PIXEL, "tab"] {
        let phone = name.parse().unwrap();
        b.ask(Request::RevokePhone { phone }).await.unwrap();
    }
    assert!(b.status().await.phones.is_empty());
    assert!(is_serving(&pass).await.is_none());
    assert_eq!(Browser::enter(&pass).await.unwrap_err(), "web.bad_pass");
    assert_eq!(there.status().await, 401);
    let phone = "tab".parse().unwrap();
    let again = b.code(Request::RevokePhone { phone }).await;
    assert_eq!(again, "web.unknown_phone");

    // `alpha` learns it as soon as it is back, whoever serves the page.
    a.resume().await;
    a.until("both are out", |s| s.phones.is_empty()).await;
    let gone = async {
        let data = a.folder.path().join("data").join("phones.json");
        while std::fs::read_to_string(&data).unwrap() != "[]" {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, gone).await.unwrap();
}

/// Each side of a split removes another phone.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_removed_during_a_split_stays_removed() {
    let [mut a, mut b] = with_page().await;
    for name in [PIXEL, "tab", "ipad"] {
        Browser::pair(&a, name).await;
    }
    b.until("all are known", |s| s.phones.len() == 3).await;
    for machine in [&mut a, &mut b] {
        machine.stop().await;
    }
    let (here, there) = (Addresses::default(), Addresses::default());
    a.addresses = here.clone();
    b.addresses = there.clone();
    for (machine, name) in [(&mut a, PIXEL), (&mut b, "tab")] {
        machine.resume().await;
        let phone = name.parse().unwrap();
        machine.ask(Request::RevokePhone { phone }).await.unwrap();
        assert_eq!(machine.status().await.phones.len(), 2);
    }
    let found = there.lock().unwrap().clone();
    here.lock().unwrap().extend(found);
    for machine in [&a, &b] {
        let left = |s: &Status| s.phones.len() == 1 && has("ipad")(s);
        machine.until("both removals count", left).await;
    }
}

/// Before they knew of each other's phones, each machine paired them on its own.
#[tokio::test(flavor = "multi_thread")]
async fn phones_that_were_paired_twice_before_an_update_stay_paired() {
    let [mut a, mut b] = with_page().await;
    let first = Browser::pair(&a, PIXEL).await;
    a.stop().await;
    // As an older version left it: a cookie of its own, under another name.
    b.stop().await;
    let token = "ab".repeat(32);
    let hash = blake3::hash(token.as_bytes());
    let old = serde_json::json!([{ "name": "ann", "token_hash": hash.as_bytes(), "paired": 1 }]);
    let list = b.folder.path().join("data").join("phones.json");
    std::fs::write(list, old.to_string()).unwrap();
    a.resume().await;
    b.resume().await;
    a.until("it knows both", |s| s.phones.len() == 2).await;
    let page = page_of(&a).await;
    let pass = first.at(&page).until_pass_for("beta").await;

    arrived().await;
    a.stop().await;
    let page = page_of(&b).await;
    let old = Browser::with_token(&page, &token);
    assert_eq!(old.status().await, 200, "the old cookie still works");
    assert!(Browser::enter_with(&pass, &old).await.unwrap().is_none());
    // They are the same device now, so removing it ends both ways in.
    let status = b.until("one phone", |s| s.phones.len() == 1).await;
    assert_eq!(status.phones[0].as_str(), PIXEL);
    let phone = PIXEL.parse().unwrap();
    b.ask(Request::RevokePhone { phone }).await.unwrap();
    assert_eq!(old.status().await, 401);
    a.resume().await;
    a.until("gone there too", |s| s.phones.is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn any_machine_can_make_a_code_for_the_one_with_the_page() {
    let [a, b] = with_page().await;
    let secret = |text: &str| Some(Secret(text.into()));
    let set = |current, new| Request::SetPin {
        current,
        new,
        password: password(),
    };
    a.ask(set(None, secret("4711"))).await.unwrap();
    b.until("the PIN", |s| s.pin_set).await;
    let mut human = b.client().await;
    let pin = Secret("4711".into());
    human.request(&Request::Unlock { pin }).await.unwrap();
    let Reply::PairCode { url, .. } = human.request(&Request::PairPhone).await.unwrap() else {
        panic!("no code");
    };
    let page = page_of(&a).await;
    assert_eq!(host(url.split('#').next().unwrap()), page);
    let code = url.split_once("#pair=").unwrap().1;
    // It is no pass, which would need no confirmation.
    let pass = pass_to(&page, code);
    until_known(&pass).await;
    assert_eq!(Browser::enter(&pass).await.unwrap_err(), "web.bad_pass");
    let phone = Browser::redeem(&page, code, PIXEL).await.unwrap();
    assert_eq!(phone.status().await, 200);
    b.until("it is known", has(PIXEL)).await;
    let again = Browser::redeem(&page, code, PIXEL).await;
    assert_eq!(again.unwrap_err(), "web.bad_code");
    // Its name is taken on every machine.
    let Reply::PairCode { url, .. } = human.request(&Request::PairPhone).await.unwrap() else {
        panic!("no code");
    };
    let code = url.split_once("#pair=").unwrap().1;
    let other = Browser::until_redeemed(&page, code, PIXEL).await;
    assert_eq!(other.name, "pixel-2");
    // One that was made with a PIN is worth nothing without it.
    let Reply::PairCode { url, .. } = human.request(&Request::PairPhone).await.unwrap() else {
        panic!("no code");
    };
    let code = url.split_once("#pair=").unwrap().1;
    arrived().await;
    a.ask(set(secret("4711"), None)).await.unwrap();
    let late = Browser::redeem(&page, code, PIXEL).await;
    assert_eq!(late.unwrap_err(), "web.bad_code");
}

/// A program there could otherwise pair itself as a phone, and with the page move
/// whatever the Human would have to accept on two machines.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_pin_only_the_machine_with_the_page_makes_codes() {
    let [a, b] = with_page().await;
    let refused = b.client().await.request(&Request::PairPhone).await;
    let failure = refused.unwrap_err().failure();
    assert_eq!(failure.code, "web.pair_there");
    assert!(failure.message.contains("alpha"), "{}", failure.message);
    assert_eq!(Browser::pair(&a, PIXEL).await.status().await, 200);
}

/// A page may ask only for the phone that shows its cookie, and no program on
/// the computer may ask at all.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_phone_gets_passes_and_only_for_itself() {
    let [a, _b] = with_page().await;
    let phone = PhoneId([7; 16]);
    let held = Vec::new();
    let asked = a.code(Request::PhonePasses { phone, held }).await;
    assert_eq!(asked, "control.locked");
    let page = page_of(&a).await;
    let stranger = Browser::with_token(&page, "00");
    let (code, _) = stranger.post("/api/passes", r#"{"held":[]}"#).await;
    assert_eq!(code, 401);
    let known = Browser::pair(&a, PIXEL).await;
    let id = r#"{"held":[],"phone":[7]}"#;
    assert_eq!(known.post("/api/passes", id).await.0, 400);
    // Not without end, since each one stays in the log.
    let mut given = 0;
    known.until_pass_for("beta").await;
    for _ in 0..12 {
        given += known.passes(&[]).await.len();
    }
    assert_eq!(given, 7);
}

/// The machines of a guest are never places for the phone of somebody else.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_machine_gets_no_phone_and_gives_no_pass() {
    let (a, b, c) = super::humans::office().await;
    turn(&a, true).await;
    turn(&c, true).await;
    b.until("the page is known", |s| s.roles.page_url.is_some())
        .await;
    let phone = Browser::pair(&a, PIXEL).await;
    phone.until_pass_for("beta").await;
    let passes = phone.passes(&[]).await;
    let names: Vec<_> = passes.iter().map(|pass| pass.machine.as_str()).collect();
    assert_eq!(names, ["beta"]);
    b.until("it is known", has(PIXEL)).await;
    assert!(c.status().await.phones.is_empty());
    let theirs = Pass {
        url: format!("http://{}/", page_of(&c).await),
        ..passes[0].clone()
    };
    assert!(is_serving(&theirs).await.is_none());
    assert_eq!(Browser::enter(&theirs).await.unwrap_err(), "web.bad_pass");
}
