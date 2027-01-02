//! Machines whose murmur was changed, and what they get by lying about https.

use std::{net::IpAddr, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use murmur_cert::{Key, Place, issue};
use murmur_proto::{PageAuthority, RoleFacts, SignedFor, Status, TrustFacts};

use crate::common::{https::*, liar::Liar, pages::*, raw::now};

/// More than the time in which the machine with the page signs.
const LATER: Duration = Duration::from_secs(6);

fn asking(url: &str, trust: TrustFacts) -> RoleFacts {
    RoleFacts {
        able: true,
        page_url: Some(url.into()),
        trust: Some(trust),
        ..RoleFacts::default()
    }
}

fn new_key() -> String {
    STANDARD.encode(Key::new().unwrap().public())
}

/// The connection of the liar comes from 127.0.0.1, so it gets nothing for any other
/// address, and nothing for what is no key.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_is_signed_for_only_where_it_really_is() {
    let [a, b, mut c] = with_page().await;
    switch(&a, true).await;
    let first = until_secure(&a, "alpha").await;
    until_secure(&b, "gamma").await;
    c.stop().await;
    let mut liar = Liar::instead_of(&c, &a).await;
    let ask = |key: &str| TrustFacts {
        wanted: true,
        asks: Some(key.into()),
        ..TrustFacts::default()
    };
    for (url, key) in [
        ("http://100.64.0.7:47801/", new_key()),
        ("http://desk.example.ts.net:47801/", new_key()),
        ("http://127.0.0.1:1/", "AAAA".into()),
        ("http://127.0.0.1:1/", "A".repeat(100_000)),
        ("https://127.0.0.1:1/", new_key()),
    ] {
        liar.pretend(asking(url, ask(&key))).await;
        let heard = |s: &Status| trust(s, "gamma").asks.as_deref() == Some(&key);
        a.until("the question", heard).await;
        tokio::time::sleep(LATER).await;
        let signed = trust(&a.status().await, "alpha").signed;
        assert!(signed.is_empty(), "{url}: {signed:?}");
    }
    // Where it really is, it gets one, for its own key only.
    let key = new_key();
    liar.pretend(asking("http://127.0.0.1:1/", ask(&key))).await;
    let is_signed = |s: &Status| !trust(s, "alpha").signed.is_empty();
    let status = a.until("signed", is_signed).await;
    let signed = &trust(&status, "alpha").signed;
    assert_eq!((signed.len(), &signed[0].key), (1, &key));
    // It cannot make this machine sign without end.
    let mut given = 1;
    for _ in 0..5 {
        let key = new_key();
        liar.pretend(asking("http://127.0.0.1:1/", ask(&key))).await;
        tokio::time::sleep(LATER).await;
        let signed = trust(&a.status().await, "alpha").signed;
        given += usize::from(signed.iter().any(|one| one.key == key));
    }
    assert_eq!(given, 3, "with the one that the real machine got");
    assert_eq!(until_secure(&a, "alpha").await, first);
}

/// Only the machine that serves the page signs. What another one offers counts for
/// nothing, however good it is.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_else_can_hand_out_certificates() {
    let [mut a, b, mut c] = with_page().await;
    // Nobody signs while the machine with the page is away and no other one serves yet.
    switch(&b, true).await;
    a.stop().await;
    c.stop().await;
    let asks = |s: &Status| trust(s, "beta").asks.is_some();
    let status = b.until("it asks", asks).await;
    let key = trust(&status, "beta").asks.unwrap();
    let machine = status.machines.iter().find(|m| m.is_this).unwrap().id;
    let mut liar = Liar::instead_of(&c, &b).await;
    let place = Place::new(IpAddr::from([127, 0, 0, 1]), None);
    let issued = issue(&[(STANDARD.decode(&key).unwrap(), place)]).unwrap();
    let mine = STANDARD.encode(&issued.authority);
    let signed = SignedFor {
        machine,
        key,
        certificate: STANDARD.encode(&issued.certificates[0]),
        authority: PageAuthority {
            certificate: mine.clone(),
            until: issued.until * 1000,
        },
    };
    let offer = TrustFacts {
        wanted: true,
        signed: vec![signed],
        ..TrustFacts::default()
    };
    let roles = asking("http://127.0.0.1:1/", offer);
    for _ in 0..3 {
        liar.pretend(roles.clone()).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let known = trust(&b.status().await, "beta").authorities;
        assert!(known.iter().all(|one| one.certificate != mine), "{known:?}");
    }
}

/// A wrong clock must not decide for ever, and another murmur decides nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_wish_from_far_in_the_future_does_not_count() {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    let [a, mut b] = with_page().await;
    b.stop().await;
    let mut liar = Liar::instead_of(&b, &a).await;
    let wish = |wanted, changed| TrustFacts {
        wanted,
        changed,
        ..TrustFacts::default()
    };
    let url = "http://127.0.0.1:1/";
    let far = now() + 40 * DAY;
    liar.pretend(asking(url, wish(true, far))).await;
    a.until("heard", |s| trust(s, "beta").changed == far).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(facts(&a, "alpha").await.trust, None);
    liar.pretend(asking(url, wish(true, now()))).await;
    until_secure(&a, "alpha").await;
    // What the Human says afterwards counts.
    switch(&a, false).await;
    until_plain(&a, "alpha").await;
}
