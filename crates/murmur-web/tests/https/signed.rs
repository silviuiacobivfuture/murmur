//! Phones that have a key: what a copied cookie and copied requests are worth.

use tokio::io::AsyncWriteExt;

use crate::{
    common::{http::read_until, setup},
    phone::{Phone, code, connect, turn_on},
};

/// Everything that a page asks for, as far as it needs no body.
const READS: [&str; 6] = [
    "/api/status",
    "/api/history",
    "/api/storage",
    "/api/nets",
    "/api/inbox",
    "/api/events",
];

#[tokio::test]
async fn a_copied_cookie_opens_nothing() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let authority = turn_on(&setup);
    let phone = Phone::new(&setup, &authority, &cookie);
    // Without a key it works as before, on both.
    assert_eq!(phone.send("GET", "/api/status", "", b"").await.status, 200);
    let mut copied = setup.stream(&cookie).await;

    let done = phone.register().await;
    assert_eq!(done.status, 204, "{}", done.text());
    assert!(setup.store.0.lock().unwrap()[0].key.is_some());
    // It listened before, and hears no more.
    read_until(&mut copied, "0\r\n\r\n").await;

    for path in READS {
        for answer in [
            phone.send("GET", path, "", b"").await,
            setup.get(path, &cookie).await,
        ] {
            assert_eq!(
                (answer.status, code(&answer).as_str()),
                (403, "web.unsigned")
            );
        }
    }
    for path in [
        "/api/lock",
        "/api/send",
        "/api/passes",
        "/api/enter",
        "/api/key",
    ] {
        for answer in [
            phone.send("POST", path, "", b"{}").await,
            setup.post(path, &cookie, "{}").await,
        ] {
            assert_eq!(code(&answer), "web.unsigned", "{path}");
        }
    }
    let upload = setup.upload(&cookie, "a.txt", b"x").await;
    assert_eq!(code(&upload), "web.unsigned");

    // The phone itself goes on.
    assert_eq!(phone.ask("GET", "/api/status", b"").await.status, 200);
    assert_eq!(phone.ask("POST", "/api/lock", b"{}").await.status, 204);
    assert_eq!(
        phone
            .ask("POST", "/api/passes", br#"{"held":[]}"#)
            .await
            .status,
        200
    );
    let passes = phone
        .ask("POST", "/api/passes", br#"{"held":[]}"#)
        .await
        .text();
    assert!(passes.contains("https://100.64.0.2:47801/") && !passes.contains("secure_url"));
}

#[tokio::test]
async fn copied_and_changed_requests_are_refused() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let authority = turn_on(&setup);
    let phone = Phone::new(&setup, &authority, &cookie);
    assert_eq!(phone.register().await.status, 204);

    let said = phone.sign("POST", "/api/lock", b"{}").await;
    let more = format!("X-Murmur-Signed: {said}\r\n");
    let changed = phone.send("POST", "/api/lock", &more, b"{ }").await;
    assert_eq!(code(&changed), "web.unsigned", "another body");
    let used = phone.send("POST", "/api/lock", &more, b"{}").await;
    assert_eq!(code(&used), "web.unsigned", "it was used up");
    let said = phone.sign("POST", "/api/lock", b"{}").await;
    let more = format!("X-Murmur-Signed: {said}\r\n");
    let first = phone.send("POST", "/api/lock", &more, b"{}").await;
    assert_eq!(first.status, 204);
    let again = phone.send("POST", "/api/lock", &more, b"{}").await;
    assert_eq!(code(&again), "web.unsigned");

    // Another phone with its own key and this cookie.
    let thief = Phone::new(&setup, &authority, &cookie);
    assert_eq!(
        code(&thief.ask("GET", "/api/status", b"").await),
        "web.unsigned"
    );
    assert_eq!(code(&thief.register().await), "web.unsigned");

    let path = "/api/upload?name=a.txt";
    let good = phone.ask("POST", path, b"hello").await;
    assert_eq!(good.status, 200, "{}", good.text());
    let said = phone.sign("POST", path, b"hello").await;
    let more = format!("X-Murmur-Signed: {said}\r\n");
    let bad = phone.send("POST", path, &more, b"hellO").await;
    assert_eq!(code(&bad), "web.unsigned");
    let kept = std::fs::read_dir(setup.folder.path().join("downloads")).unwrap();
    assert_eq!(kept.count(), 1, "only the good one");
}

#[tokio::test]
async fn live_updates_begin_with_a_signature_in_the_address() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let authority = turn_on(&setup);
    let phone = Phone::new(&setup, &authority, &cookie);
    phone.register().await;
    let said = phone.sign("GET", "/api/events", b"").await;
    let request = format!(
        "GET /api/events?signed={said} HTTP/1.1\r\nHost: {}\r\nCookie: {cookie}\r\n\r\n",
        setup.host
    );
    let mut stream = connect(&setup.host, &authority).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    read_until(&mut stream, "\"beat\"").await;
    let mut stream = connect(&setup.host, &authority).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    read_until(&mut stream, "web.unsigned").await;
}

#[tokio::test]
async fn a_key_is_given_once_and_only_over_https() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let authority = turn_on(&setup);
    let phone = Phone::new(&setup, &authority, &cookie);
    let plain = setup.post("/api/key", &cookie, &phone.introduction()).await;
    assert_eq!(plain.status, 404, "{}", plain.text());
    // Somebody else's public key, without the other half.
    let other = Phone::new(&setup, &authority, &cookie);
    let body = other.introduction();
    let borrowed = phone.ask("POST", "/api/key", body.as_bytes()).await;
    assert_eq!(code(&borrowed), "web.unsigned");
    for bad in [r#"{"key":""}"#, r#"{"key":"AAAA"}"#, "{}"] {
        let refused = phone.ask("POST", "/api/key", bad.as_bytes()).await;
        assert_eq!(code(&refused), "web.invalid", "{bad}");
    }
    assert!(setup.store.0.lock().unwrap()[0].key.is_none());

    assert_eq!(phone.register().await.status, 204);
    assert_eq!(phone.register().await.status, 204, "the answer was lost");
    let other = phone.ask("POST", "/api/key", body.as_bytes()).await;
    assert_eq!(code(&other), "web.key_known");
    // Its removal counts as before.
    setup.phones.revoke(&"pixel".parse().unwrap()).unwrap();
    let gone = phone.send("GET", "/api/status", "", b"").await;
    assert_eq!(code(&gone), "web.not_paired");
}
