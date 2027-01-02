//! Https beside http, on the same port, and phones that sign.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/phone.rs"]
mod phone;
#[path = "https/signed.rs"]
mod signed;

use std::time::Duration;

use common::{
    http::{converse, read_until},
    setup,
};
use phone::{Phone, certificate, code, connect, turn_on};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const SOON: Duration = Duration::from_secs(5);

#[tokio::test]
async fn both_are_on_one_port_and_http_stays_as_it_was() {
    let setup = setup(0).await;
    let plain = setup.pair().await;
    let before = setup.get("/", "").await.head;
    let (foreign, ..) = certificate();
    assert!(connect(&setup.host, &foreign).await.is_err(), "it is off");

    let authority = turn_on(&setup);
    let phone = Phone::new(&setup, &authority, "");
    let page = phone.send("GET", "/", "", b"").await;
    assert_eq!(page.status, 200);
    let policy = page.header("content-security-policy").unwrap();
    assert!(policy.contains("connect-src 'self' http://*:47801 https://*:47801;"));
    for answer in [&page, &setup.get("/", "").await] {
        assert_eq!(answer.header("strict-transport-security"), None);
    }
    let without_date = |head: &str| -> Vec<String> {
        let lines = head.lines().filter(|line| !line.starts_with("date"));
        lines.map(str::to_owned).collect()
    };
    let after = setup.get("/", "").await.head;
    assert_eq!(without_date(&after), without_date(&before));
    assert_eq!(setup.get("/api/status", &plain).await.status, 200);

    // Who does not know the authority, and older protocols, get nothing.
    assert!(connect(&setup.host, &foreign).await.is_err());
    let http = Phone::new(&setup, &authority, &plain);
    assert_eq!(http.send("GET", "/api/status", "", b"").await.status, 200);
}

#[tokio::test]
async fn a_phone_that_signs_in_over_https_gets_a_cookie_only_for_that() {
    let setup = setup(0).await;
    let authority = turn_on(&setup);
    let phone = Phone::new(&setup, &authority, "");
    let password = common::nets::PASSWORD;
    let body = format!(r#"{{"password":"{password}","name":"pixel"}}"#);
    let paired = phone.send("POST", "/api/signin", "", body.as_bytes()).await;
    assert_eq!(paired.status, 200, "{}", paired.text());
    let port = setup.server.port();
    let cookie = paired.header("set-cookie").unwrap();
    assert!(
        cookie.starts_with(&format!("__Host-murmur-{port}=")),
        "{cookie}"
    );
    for part in ["; Secure", "; HttpOnly", "; SameSite=Strict", "; Path=/;"] {
        assert!(cookie.contains(part), "{cookie}");
    }
    let cookie = cookie.split(';').next().unwrap();
    let phone = Phone::new(&setup, &authority, cookie);
    assert_eq!(phone.send("GET", "/api/status", "", b"").await.status, 200);
    assert_eq!(setup.get("/api/status", cookie).await.status, 401);
    // The page over http is another origin.
    let host = &setup.host;
    let stream = connect(host, &authority).await.unwrap();
    let request = format!(
        "POST /api/lock HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\n\
         Content-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    let refused = converse(stream, request.as_bytes()).await;
    assert_eq!(code(&refused), "web.wrong_origin");
    let https = format!("https://{host}");
    let refused = setup.post_from(host, Some(&https), "/api/lock", "", "{}");
    assert_eq!(code(&refused.await), "web.wrong_origin");
}

#[tokio::test]
async fn turning_it_off_ends_what_is_open_and_a_new_certificate_does_not() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let authority = turn_on(&setup);
    let mut stream = connect(&setup.host, &authority).await.unwrap();
    let request = format!(
        "GET /api/events HTTP/1.1\r\nHost: {}\r\nCookie: {cookie}\r\n\r\n",
        setup.host
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    read_until(&mut stream, "\"beat\"").await;
    let mut plain = setup.stream(&cookie).await;

    let next = turn_on(&setup);
    assert!(connect(&setup.host, &authority).await.is_err());
    connect(&setup.host, &next).await.unwrap();
    let still = timeout(Duration::from_millis(300), stream.read_u8()).await;
    assert!(!matches!(still, Ok(Err(_))), "{still:?}");

    setup.https.turn_off();
    let ended = async { while stream.read_u8().await.is_ok() {} };
    timeout(SOON, ended).await.unwrap();
    assert!(connect(&setup.host, &next).await.is_err());
    let still = timeout(Duration::from_millis(300), async {
        while plain.read_u8().await.is_ok() {}
    });
    assert!(still.await.is_err(), "http goes on");
}

/// Half of a handshake takes up a place like any other connection, and gives it back.
#[tokio::test(start_paused = true)]
async fn whoever_does_not_go_on_is_let_go() {
    let setup = setup(0).await;
    turn_on(&setup);
    let begin = async |bytes: &[u8]| {
        let mut stream = TcpStream::connect(&setup.host).await.unwrap();
        stream.write_all(bytes).await.unwrap();
        // The clock stands still meanwhile, so the page's limit begins before the one here.
        let moment = || std::thread::sleep(Duration::from_millis(100));
        tokio::task::spawn_blocking(moment).await.unwrap();
        stream
    };
    for (bytes, limit) in [(&b""[..], 31), (b"\x16", 11), (b"\x16\x03\x01\x02\x00", 11)] {
        let mut stream = begin(bytes).await;
        let ended = timeout(Duration::from_secs(limit), stream.read(&mut [0; 64])).await;
        assert!(ended.is_ok(), "{bytes:?}");
    }
    // The clock only goes on by itself while no such task runs. Otherwise it could jump to
    // the end of the first ones before all are open.
    let (release, held) = std::sync::mpsc::channel::<()>();
    let clock = tokio::task::spawn_blocking(move || held.recv());
    let mut open = Vec::new();
    for _ in 0..24 {
        open.push(begin(b"\x16").await);
    }
    // One more from the same device is closed at once, whatever it speaks.
    let mut refused = begin(b"").await;
    drop(release);
    assert!(clock.await.unwrap().is_err());
    let ended = timeout(Duration::from_secs(1), refused.read(&mut [0; 64])).await;
    assert!(matches!(ended, Ok(Ok(0) | Err(_))), "{ended:?}");
}
