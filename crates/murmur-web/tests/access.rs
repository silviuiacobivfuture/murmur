//! Who gets in, and how they are shut out again.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use common::{http::*, setup};
use murmur_core::Diagnostic;
use murmur_web::{Config, Https, Phones, Server, WebError};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn an_unpaired_phone_gets_the_page_and_nothing_else() {
    let setup = setup(0).await;
    let page = setup.get("/", "").await;
    assert_eq!(page.status, 200);
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        // Kept, so that it opens while the computer is down.
        ("cache-control", "private, max-age=31536000"),
    ] {
        assert_eq!(page.header(name), Some(value));
    }
    let policy = page.header("content-security-policy").unwrap();
    assert!(policy.contains("default-src 'none'") && !policy.contains("unsafe"));

    let file = format!("/api/file/{}", "ab".repeat(32));
    for path in [
        "/api/status",
        "/api/history",
        "/api/events",
        &file,
        "/api/x",
    ] {
        for cookie in ["", "murmur=1", "other=2"] {
            let answer = setup.get(path, cookie).await;
            assert_eq!(answer.status, 401, "{path}");
            assert!(answer.text().contains("web.not_paired"));
            assert_eq!(answer.header("cache-control"), Some("no-store"));
        }
    }
    for path in [
        "decide",
        "policy",
        "asks/room",
        "asks/defaults",
        "send",
        "machine",
        "dismiss",
    ] {
        let answer = setup.post(&format!("/api/{path}"), "", "{}").await;
        assert_eq!(answer.status, 401, "{path}");
    }
    assert!(setup.daemon.asked().is_empty());
}

#[tokio::test]
async fn a_code_pairs_exactly_one_phone() {
    let setup = setup(0).await;
    let code = setup.code();
    let answer = setup.redeem(&code).await;
    let cookie = answer.header("set-cookie").unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    let cookie = cookie.split(';').next().unwrap();
    assert_eq!(setup.get("/api/status", cookie).await.status, 200);

    let again = setup.redeem(&code).await;
    assert_eq!(again.status, 403);
    assert!(again.text().contains("web.bad_code"));
    assert!(again.header("set-cookie").is_none());

    // Only a hash is stored.
    let token = cookie.split_once('=').unwrap().1;
    let stored = serde_json::to_string(&*setup.store.0.lock().unwrap()).unwrap();
    assert!(stored.contains("pixel") && !stored.contains(token));
    assert_eq!(setup.phones.list().len(), 1);
}

#[tokio::test]
async fn two_phones_racing_for_one_code_cannot_both_win() {
    let setup = setup(0).await;
    let code = setup.code();
    let (a, b, c) = tokio::join!(
        setup.redeem(&code),
        setup.redeem(&code),
        setup.redeem(&code)
    );
    let won = [a, b, c].iter().filter(|x| x.status == 200).count();
    assert_eq!((won, setup.phones.list().len()), (1, 1));
}

#[tokio::test]
async fn an_expired_code_is_refused() {
    let setup = setup(0).await;
    let code = setup.code();
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(5 * 60)).await;
    tokio::time::resume();
    let answer = setup.redeem(&code).await;
    assert_eq!(answer.status, 403);
    assert!(setup.phones.list().is_empty());
}

#[tokio::test]
async fn guessing_is_slowed_but_a_paired_phone_keeps_working() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    for _ in 0..10 {
        assert_eq!(setup.redeem(&"0".repeat(32)).await.status, 403);
    }
    let blocked = setup.redeem(&setup.code()).await;
    assert_eq!(blocked.status, 429);
    assert!(blocked.header("retry-after").is_some());
    let name = cookie.split_once('=').unwrap().0;
    let wrong = setup.get("/api/status", &format!("{name}=0")).await;
    assert_eq!(wrong.status, 429);
    assert_eq!(setup.get("/api/status", &cookie).await.status, 200);
}

#[tokio::test]
async fn other_hosts_and_origins_are_refused() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let port = setup.host.split_once(':').unwrap().1;
    let body = r#"{"to":"docs@laptop","text":"x","reply_to":null}"#;

    let named = format!("station.example.ts.net:{port}");
    let own = format!("http://{named}");
    let answer = setup
        .post_from(&named, Some(&own), "/api/send", &cookie, body)
        .await;
    assert_eq!(answer.status, 200);
    assert_eq!(setup.daemon.asked().len(), 1);

    for host in ["evil.example", "localhost", &format!("evil.example:{port}")] {
        let get = format!(
            "GET /api/status HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"
        );
        let answer = exchange(&setup.host, get.as_bytes()).await;
        assert_eq!(answer.status, 403, "{host}");
        assert!(answer.text().contains("web.wrong_host"));
        // The page itself is not served to a rebound name either.
        let page = format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        assert_eq!(exchange(&setup.host, page.as_bytes()).await.status, 403);
    }
    let proxied = format!(
        "GET http://{}/api/status HTTP/1.1\r\nHost: {}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n",
        setup.host, setup.host
    );
    assert_eq!(exchange(&setup.host, proxied.as_bytes()).await.status, 403);

    let other_port = "http://127.0.0.1:1";
    for origin in [
        None,
        Some("null"),
        Some("http://evil.example"),
        Some(other_port),
    ] {
        for path in ["/api/send", "/api/pair"] {
            let answer = setup
                .post_from(&setup.host, origin, path, &cookie, body)
                .await;
            assert_eq!(answer.status, 403, "{origin:?}");
            assert!(answer.text().contains("web.wrong_origin"));
        }
    }
    assert_eq!(setup.daemon.asked().len(), 1);
}

#[tokio::test]
async fn revoking_ends_live_streams_and_access_at_once() {
    let setup = setup(0).await;
    let (first, second) = (setup.pair().await, setup.pair().await);
    let mut ended = setup.stream(&first).await;
    let mut kept = setup.stream(&second).await;

    setup.phones.revoke(&"pixel".parse().unwrap()).unwrap();
    let mut rest = Vec::new();
    let mut chunk = [0; 1024];
    let end = async {
        // The chunked body is finished; the connection itself may stay open.
        while !rest.ends_with(b"0\r\n\r\n") {
            let length = ended.read(&mut chunk).await.unwrap();
            assert!(length > 0);
            rest.extend_from_slice(&chunk[..length]);
        }
    };
    tokio::time::timeout(Duration::from_millis(500), end)
        .await
        .unwrap();
    assert_eq!(setup.get("/api/status", &first).await.status, 401);
    assert_eq!(setup.get("/api/events", &first).await.status, 401);
    let refused = setup.get("/api/status", &first).await;
    assert!(refused.header("set-cookie").unwrap().contains("Max-Age=0"));

    setup.daemon.tell(murmur_proto::Activity::StatusChanged);
    read_until(&mut kept, "status_changed").await;
    assert_eq!(setup.get("/api/status", &second).await.status, 200);
    assert_eq!(setup.phones.list()[0].name.as_str(), "pixel-2");
}

#[tokio::test]
async fn it_listens_only_where_it_may() {
    let folder = tempfile::tempdir().unwrap();
    let start = async |listen: &str| {
        let config = Config {
            listen: listen.parse().unwrap(),
            names: Vec::new(),
            daemon: folder.path().join("daemon.sock"),
            downloads: folder.path().join("downloads"),
            pass: None,
            book: None,
            https: Https::default(),
        };
        let phones = Phones::open(Box::<common::Memory>::default()).unwrap();
        Server::start(config, phones).await
    };
    for open in ["0.0.0.0:0", "[::]:0", "[::ffff:0.0.0.0]:0"] {
        assert_eq!(start(open).await.err(), Some(WebError::OpenAddress));
    }
    let missing = start("192.0.2.1:8787").await.err().unwrap();
    assert_eq!(missing, WebError::AddressMissing);
    assert!(missing.fix().contains("Tailscale"));

    let server = start("127.0.0.1:0").await.unwrap();
    let address = server.url()[7..].trim_end_matches('/').to_owned();
    assert_eq!(start(&address).await.err(), Some(WebError::AddressInUse));
    server.stop().await;
    assert!(start(&address).await.is_ok());
}

#[tokio::test]
async fn one_address_cannot_hold_every_connection() {
    let setup = setup(0).await;
    let mut open = Vec::new();
    for _ in 0..24 {
        open.push(tokio::net::TcpStream::connect(&setup.host).await.unwrap());
    }
    let mut refused = tokio::net::TcpStream::connect(&setup.host).await.unwrap();
    let _ = refused.write_all(b"GET / HTTP/1.1\r\n").await;
    let closed = refused.read(&mut [0; 8]).await;
    assert!(matches!(closed, Ok(0) | Err(_)));
    open.clear();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(setup.get("/", "").await.status, 200);
}
