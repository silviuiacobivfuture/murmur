//! Https on the pages of several machines, with whole daemons.

use murmur_proto::{LoginAsk, Request, Secret, Status};

use crate::common::{https::*, pages::*, phone::Browser, *};

/// What is stored on a machine whose daemon has stopped, as its own program reads it.
fn stored(machine: &mut Machine) -> String {
    machine.as_own = true;
    #[derive(serde::Deserialize)]
    struct Stored {
        storage_key: [u8; 32],
    }
    let data = crate::common::raw::data(machine);
    let json = std::fs::read(data.join("session.json")).unwrap();
    let stored: Stored = serde_json::from_slice(&json).unwrap();
    let store = murmur_store::Store::open(&data.join("murmur.db"), &stored.storage_key).unwrap();
    let kept = store.setting("phone_app").unwrap().unwrap();
    let (_, text): (u64, String) = murmur_proto::decode(&kept).unwrap();
    text
}

#[tokio::test(flavor = "multi_thread")]
async fn all_pages_get_https_from_one_authority_that_is_gone() {
    let [mut a, b, c] = with_page().await;
    let machines = [(&a, "alpha"), (&b, "beta"), (&c, "gamma")];
    for (machine, name) in machines {
        assert_eq!(facts(machine, name).await.trust, None, "it is off");
    }
    let page = page_of(&a).await;
    // Not on the machine with the page, which has to hear of it.
    switch(&c, true).await;
    let mut all = Vec::new();
    for (machine, name) in machines {
        let secure = until_secure(&b, name).await;
        assert_eq!(until_secure(machine, name).await, secure);
        all.push(secure);
    }
    let answer = all[0].send("GET /", "", "").await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let lower = answer.to_ascii_lowercase();
    assert!(!lower.contains("strict-transport-security"));
    assert_eq!(all[0].host, page);
    assert!(all.iter().all(|one| one.authority == all[0].authority));
    assert!(is_open_over_http(&a).await);
    // Nobody asks any more, and what was signed is forgotten.
    let is_done = |s: &Status| {
        let facts = ["alpha", "beta", "gamma"].map(|name| trust(s, name));
        facts
            .iter()
            .all(|f| f.asks.is_none() && f.signed.is_empty())
    };
    b.until("all have theirs", is_done).await;

    a.stop().await;
    let kept: serde_json::Value = serde_json::from_str(&stored(&mut a)).unwrap();
    assert_eq!(kept["asked"], serde_json::Value::Null);
    let certificates = kept["certificates"].as_array().unwrap();
    assert_eq!(certificates.len(), 1);
    // The only key is that of this machine's own certificate.
    let secret: Vec<u8> = serde_json::from_value(certificates[0]["secret"].clone()).unwrap();
    let own = murmur_cert::Key::read(&secret).unwrap().public();
    let is_in = |whole: &[u8], part: &[u8]| whole.windows(part.len()).any(|at| at == part);
    let certificate = &certificates[0]["certificate"];
    let certificate: Vec<u8> = serde_json::from_value(certificate.clone()).unwrap();
    assert!(is_in(&certificate, &own) && !is_in(&all[0].authority, &own));

    // A phone that trusts it goes on after a restart.
    a.resume().await;
    until_served(&[&a], "alpha").await;
    let again = until_secure(&a, "alpha").await;
    assert_eq!(again.authority, all[0].authority);
    again.send("GET /", "", "").await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_turned_off_and_on_everywhere_with_the_same_certificates() {
    let [a, b] = with_page().await;
    switch(&a, true).await;
    let first = until_secure(&a, "alpha").await;
    let second = until_secure(&b, "beta").await;
    switch(&b, false).await;
    until_plain(&a, "alpha").await;
    until_plain(&b, "beta").await;
    assert!(first.connect().await.is_err() && second.connect().await.is_err());
    assert!(is_open_over_http(&a).await);
    switch(&a, true).await;
    assert_eq!(until_secure(&a, "alpha").await, first);
    let again = until_secure(&b, "beta").await;
    assert_eq!(again, second);
}

/// A new machine gets its own, and nobody has to install anything for the others.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_machine_changes_nothing_for_the_others() {
    let [a, b] = with_page().await;
    switch(&a, true).await;
    let first = until_secure(&a, "alpha").await;
    let second = until_secure(&b, "beta").await;
    let c = Machine::start_timed(&a.addresses, quick()).await;
    c.join("gamma", PASSWORD).await.unwrap();
    let third = until_secure(&c, "gamma").await;
    assert_ne!(third.authority, first.authority);
    assert_eq!(until_secure(&a, "alpha").await, first);
    assert_eq!(until_secure(&a, "beta").await, second);

    // One that was removed has no https any more, and keeps nothing of it.
    let lost = LoginAsk::Remove {
        machine: "gamma".parse().unwrap(),
        password: Secret(PASSWORD.into()),
    };
    a.ask(Request::Login(lost)).await.unwrap();
    let is_removed = |s: &Status| s.problems.iter().any(|p| p.code == "room.removed");
    c.until("it was removed", is_removed).await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let mut c = c;
    c.stop().await;
    assert_eq!(stored(&mut c), "");
    assert_eq!(until_secure(&a, "beta").await, second);
}

/// A phone on the page over https gets passes that lead to other pages over https.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_stays_on_https_when_another_machine_takes_over() {
    let [mut a, b] = with_page().await;
    switch(&a, true).await;
    let (first, second) = (
        until_secure(&a, "alpha").await,
        until_secure(&a, "beta").await,
    );
    let phone = Browser::pair(&a, "pixel").await;
    let plain = phone.until_pass_for("beta").await;
    assert_eq!(plain.url, format!("http://{}/", second.host));
    let cookie = phone.cookie();
    let answer = first.send("POST /api/passes", &cookie, r#"{"held":[]}"#);
    let answer = answer.await.unwrap();
    assert!(
        answer.contains(&format!("\"https://{}/\"", second.host)),
        "{answer}"
    );

    // It trusts the next one. The first one then leads there, over
    // https whoever came over https.
    a.stop().await;
    let page = page_of(&b).await;
    let there = second.at(&page);
    there.send("GET /", "", "").await.unwrap();
    a.resume().await;
    a.until("no page here", |s| s.web.is_none()).await;
    let first = until_secure(&a, "alpha").await;
    until_signpost(&first.host, "beta").await;
    let sign = first.send("GET /", "", "").await.unwrap();
    assert!(sign.contains(&format!("https://{page}/")), "{sign}");
    let sign = open(&first.host, "/").await.unwrap();
    assert!(
        sign.contains(&format!("http://{page}/")) && !sign.contains(&format!("https://{page}"))
    );
}
