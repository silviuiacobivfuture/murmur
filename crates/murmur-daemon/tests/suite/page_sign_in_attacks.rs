//! Attacks on signing in: guessing on several machines, sign-ins that were stolen or ended,
//! the page of a guest, a false address, and a machine that was removed.

use std::time::Duration;

use murmur_proto::{
    Event, LoginAsk, PageAsk, PageFacts, PageRank, PageTry, Pass, PhoneId, Request, RoleFacts,
    Status,
};

use crate::common::{
    liar::Liar,
    pages::*,
    phone::{Browser, is_serving, pass_to},
    *,
};

const PIXEL: &str = "pixel";
const WRONG: &str = "a wrong password";

/// Tries until a pause is told, and returns how many were compared.
async fn guess(page: &str) -> usize {
    for tried in 0..50 {
        match Browser::sign_in(page, WRONG, "evil").await {
            Ok(_) => panic!("a wrong password opened the page"),
            Err(code) if code == "page.pause" => return tried,
            Err(_) => {}
        }
    }
    panic!("there is no pause");
}

/// Whoever waits on one machine waits on all of them, also with the right password, and
/// also after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn guessing_on_another_machine_gains_nothing() {
    let [mut a, mut b] = with_page().await;
    let first = page_of(&a).await;
    assert!(guess(&first).await <= 5);
    let right = Browser::sign_in(&first, PASSWORD, PIXEL).await;
    assert_eq!(right.unwrap_err(), "page.pause", "it tells nothing");

    // Longer pauses, which the next machine has to know.
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let _ = Browser::sign_in(&first, WRONG, "evil").await;
    }
    tokio::time::sleep(quick().look * 3).await;
    a.stop().await;
    until_served(&[&b], "beta").await;
    assert_eq!(guess(&page_of(&b).await).await, 0, "they count together");
    b.stop().await;
    b.resume().await;
    until_served(&[&b], "beta").await;
    assert_eq!(guess(&page_of(&b).await).await, 0, "a restart helps nobody");
    assert!(b.status().await.phones.is_empty());
}

/// Many at once must not all be the first.
#[tokio::test(flavor = "multi_thread")]
async fn guessing_at_the_same_time_gains_nothing() {
    let [a] = with_page().await;
    let page = page_of(&a).await;
    let tries = (0..20).map(|_| {
        let page = page.clone();
        tokio::spawn(async move { Browser::sign_in(&page, WRONG, "evil").await })
    });
    let tries: Vec<_> = tries.collect();
    let mut compared = 0;
    for one in tries {
        let code = one.await.unwrap().unwrap_err();
        compared += usize::from(!["page.pause", "web.throttled", "web.busy"].contains(&&*code));
    }
    assert!(compared <= 5, "{compared}");
}

/// Only the page hands a password over, since it alone knows where somebody is.
#[tokio::test(flavor = "multi_thread")]
async fn no_program_on_the_computer_signs_in_for_the_page() {
    let [a] = with_page().await;
    let sign_in = Request::Page(PageAsk::SignIn {
        password: password().unwrap(),
        name: PIXEL.parse().unwrap(),
        from: "127.0.0.1".parse().unwrap(),
    });
    assert!(a.client().await.request(&sign_in).await.is_err());
    let known = a.code(sign_in).await;
    assert_eq!(known, "control.locked");
    assert!(a.status().await.phones.is_empty());
}

/// A stolen cookie works on no other machine, and on none after it was ended.
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_or_old_sign_in_opens_nothing() {
    let [mut a, b] = with_page().await;
    let phone = Browser::pair(&a, PIXEL).await;
    let elsewhere = {
        let status = a.status().await;
        let page = status.roles.page.unwrap();
        let other = page.machines.into_iter().find(|one| !one.is_this);
        host(&other.unwrap().url.unwrap())
    };
    // There it does not even say that it is known.
    let (code, said) = phone
        .at(&elsewhere)
        .post("/api/passes", r#"{"held":[]}"#)
        .await;
    assert_eq!(code, 409, "{said}");
    assert!(!said.contains("\"code\":\"\""), "{said}");
    move_to(&a, Some("beta")).await;
    until_served(&[&a, &b], "beta").await;
    let there = page_of(&b).await;
    assert_eq!(phone.at(&there).status().await, 401);
    let guessed = Browser::with_token(&there, &"00".repeat(32));
    assert_eq!(guessed.status().await, 401);

    // It was ended while the machine that gave it was off.
    move_to(&b, None).await;
    a.stop().await;
    b.ask(Request::Page(PageAsk::EndAll { keep: None }))
        .await
        .unwrap();
    a.resume().await;
    a.until("no device", |s| s.phones.is_empty()).await;
    let old = phone.at(&page_of_any(&a).await);
    let (code, _) = old.post("/api/passes", r#"{"held":[]}"#).await;
    assert_ne!(code, 200, "it gets no pass any more");
}

/// Of this machine, whether it serves the page or leads there.
async fn page_of_any(machine: &Machine) -> String {
    let url = |status: &Status| {
        let page = status.roles.page.clone()?;
        page.machines.into_iter().find(|one| one.is_this)?.url
    };
    let status = machine.until("its address", |s| url(s).is_some()).await;
    host(&url(&status).unwrap())
}

/// The password, the cookie and the passes of one Human are worth nothing on the page of
/// another one, and the other way round.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_of_a_guest_lets_in_nobody_else() {
    let (a, b, c) = super::humans::office().await;
    turn(&a, true).await;
    turn(&c, true).await;
    let (own, theirs) = (page_of(&a).await, page_of(&c).await);
    let wrong = Browser::sign_in(&theirs, PASSWORD, PIXEL).await;
    assert!(wrong.is_err(), "the password of the owner");
    let wrong = Browser::sign_in(&own, GUESTS, PIXEL).await;
    assert!(wrong.is_err(), "the password of the guest");
    let phone = Browser::pair(&a, PIXEL).await;
    assert_eq!(phone.at(&theirs).status().await, 401);
    let pass = phone.until_pass_for("beta").await;
    let passes = phone.passes(&[]).await;
    assert!(passes.iter().all(|pass| pass.machine.as_str() != "gamma"));
    let stolen = Pass {
        url: format!("http://{theirs}/"),
        ..pass
    };
    assert!(is_serving(&stolen).await.is_none());
    assert_eq!(Browser::enter(&stolen).await.unwrap_err(), "web.bad_pass");
    b.until("the device", |s| s.phones.len() == 1).await;
    assert!(c.status().await.phones.is_empty());
}

fn boasts(url: &str) -> RoleFacts {
    RoleFacts {
        page_url: Some(url.into()),
        serving: true,
        able: true,
        page: Some(PageRank {
            since: 1,
            portable: false,
            reaches: 9,
            up: 1,
        }),
        ..RoleFacts::default()
    }
}

/// A machine whose murmur was changed names the address of somebody else. No browser goes
/// there, and the page stays where it is.
#[tokio::test(flavor = "multi_thread")]
async fn no_browser_is_sent_to_an_address_that_is_not_one_of_the_human() {
    let [mut a, b, mut c] = with_page().await;
    let first = page_of(&a).await;
    let post = {
        let page = a.status().await.roles.page.unwrap();
        let beta = page.machines.iter().find(|one| one.name.as_str() == "beta");
        host(beta.unwrap().url.as_ref().unwrap())
    };
    c.stop().await;
    (a.as_own, c.as_own) = (true, true);
    let mut to_a = Liar::instead_of(&c, &a).await;
    for url in [
        "http://192.0.2.7:47801/",
        "http://evil.example:47801/",
        "https://192.0.2.7/",
        "javascript:alert(1)",
    ] {
        to_a.pretend(boasts(url)).await;
        tokio::time::sleep(quick().look * 3).await;
        assert_eq!(page_of(&a).await, first, "{url}");
        for host in [&first, &post] {
            let page = open(host, "/").await.unwrap();
            assert!(!page.contains(url), "{url}: {page}");
        }
    }
    until_served(&[&a, &b], "alpha").await;
}

/// One that lies about wrong passwords and choices far in the future shuts nobody out for
/// ever.
#[tokio::test(flavor = "multi_thread")]
async fn what_another_machine_says_shuts_nobody_out_for_ever() {
    let [mut a, mut b] = with_page().await;
    b.stop().await;
    (a.as_own, b.as_own) = (true, true);
    let mut liar = Liar::instead_of(&b, &a).await;
    let far = raw::now() + 400 * 24 * 60 * 60 * 1000;
    let from = "127.0.0.1".parse().unwrap();
    let choice = murmur_proto::PageChoice {
        on: false,
        ..Default::default()
    };
    let facts = PageFacts {
        choice: Some((far, choice)),
        tries: vec![PageTry {
            from,
            own: true,
            wrong: 1,
            at: far,
            right: 0,
        }],
        ..PageFacts::default()
    };
    liar.pretend_page(RoleFacts::default(), facts).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    page_of(&a).await;
    let phone = Browser::pair(&a, PIXEL).await;
    assert_eq!(phone.status().await, 200);
}

/// The devices that came through a machine are out once it is removed, it serves no page
/// of theirs any more, and no browser goes there.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_was_removed_has_no_part_in_the_page() {
    let [mut a, b, mut c] = with_page().await;
    let page = page_of(&a).await;
    let honest = Browser::pair(&a, PIXEL).await;
    honest.until_pass_for("gamma").await;
    c.until("the device", |s| s.phones.len() == 1).await;
    a.as_own = true;
    let id = raw::Raw::id_of(&a);
    c.stop().await;
    c.as_own = true;
    let mut liar = Liar::instead_of(&c, &a).await;
    // It lets a device of its own in.
    let (phone, code) = (PhoneId([9; 16]), "ab".repeat(32));
    let hash = *blake3::hash(code.as_bytes()).as_bytes();
    let name = Some("tablet".parse().unwrap());
    liar.claim(Event::Phone { phone, name }).await;
    let pass = Event::PhonePass {
        phone,
        machine: id,
        hash,
        pairs: false,
    };
    liar.claim(pass).await;
    let pass = pass_to(&page, &code);
    phone::until_known(&pass).await;
    let thief = Browser::enter(&pass).await.unwrap();
    assert_eq!(thief.status().await, 200);

    // Out of the group that has the page, and not only out of a room.
    let lost = LoginAsk::Remove {
        machine: "gamma".parse().unwrap(),
        password: password().unwrap(),
    };
    b.ask(Request::Login(lost)).await.unwrap();
    let out = async {
        while thief.status().await != 401 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, out).await.unwrap();
    assert_eq!(honest.status().await, 200);
    let passes = honest.passes(&[]).await;
    assert!(passes.iter().all(|pass| pass.machine.as_str() != "gamma"));
    drop(liar);
    for machine in [&a, &b] {
        let is_gone = |s: &Status| {
            let page = s.roles.page.as_ref();
            page.is_some_and(|page| page.machines.iter().all(|one| one.name.as_str() != "gamma"))
        };
        machine.until("it is not in the list", is_gone).await;
    }
    // What is left on the removed machine opens nothing there.
    c.as_own = false;
    c.resume().await;
    c.until("no page there", |s| s.web.is_none()).await;
}
