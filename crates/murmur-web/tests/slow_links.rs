//! How much a phone has to load.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Read;

use common::{Setup, data, http::*, setup};
use flate2::read::GzDecoder;

async fn get(setup: &Setup, path: &str, cookie: &str, more: &str) -> Answer {
    let host = &setup.host;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\n\
         Accept-Encoding: gzip, deflate\r\n{more}Connection: close\r\n\r\n"
    );
    exchange(host, request.as_bytes()).await
}

fn unpack(answer: &Answer) -> Vec<u8> {
    let mut content = Vec::new();
    let mut decoder = GzDecoder::new(answer.body.as_slice());
    decoder.read_to_end(&mut content).unwrap();
    content
}

#[tokio::test]
async fn the_page_is_small_and_loaded_only_once() {
    let setup = setup(0).await;
    let mut total = 0;
    for path in ["/", "/page.js", "/page.css"] {
        let plain = setup.get(path, "").await;
        assert_eq!(plain.header("content-encoding"), None);
        let small = get(&setup, path, "", "").await;
        assert_eq!(small.header("content-encoding"), Some("gzip"), "{path}");
        assert_eq!(unpack(&small), plain.body, "{path}");
        total += small.body.len();

        let tag = small.header("etag").unwrap();
        let again = format!("If-None-Match: \"other\", {tag}\r\n");
        let again = get(&setup, path, "", &again).await;
        assert_eq!((again.status, again.body.len()), (304, 0), "{path}");
        assert!(again.header("content-security-policy").is_some());
        let old = get(&setup, path, "", "If-None-Match: \"other\"\r\n").await;
        assert_eq!(old.status, 200);
    }
    // `scripts/budgets.py` compares it with the last release.
    println!("budget page_bytes {total}");
    assert!(total < 128_000, "{total} bytes");
}

#[tokio::test]
async fn long_answers_are_compressed_for_those_who_can_read_them() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let texts = (0..100).map(|number| {
        let text = format!("Message {number} about something else");
        data::message(number, (1, "station", ""), (3, "docs@laptop"), 0, &text)
    });
    setup.daemon.world.lock().unwrap().history = texts.collect();
    let path = "/api/history?limit=100";
    let plain = setup.get(path, &cookie).await;
    assert_eq!(plain.header("content-encoding"), None);
    let small = get(&setup, path, &cookie, "").await;
    assert_eq!(small.header("cache-control"), Some("no-store"));
    assert_eq!(unpack(&small), plain.body);
    assert!(
        small.body.len() * 5 < plain.body.len(),
        "{}",
        small.body.len()
    );
    // Not worth it for a short one.
    let short = get(&setup, "/api/history?limit=1", &cookie, "").await;
    assert_eq!(short.header("content-encoding"), None);
}
