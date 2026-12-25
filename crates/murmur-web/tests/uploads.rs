//! Files on their way from the page.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{path::PathBuf, time::Duration};

use common::{Setup, http::exchange, setup};
use murmur_proto::{Failure, Request};
use serde_json::json;
use tokio::io::AsyncWriteExt;

fn left(setup: &Setup) -> Vec<PathBuf> {
    let folder = setup.folder.path().join("downloads");
    let entries = std::fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().path()).collect()
}

async fn id(setup: &Setup, cookie: &str, name: &str, content: &[u8]) -> String {
    let answer = setup.upload(cookie, name, content).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    serde_json::from_slice(&answer.body).unwrap()
}

#[tokio::test]
async fn an_uploaded_file_is_sent_with_a_message_and_deleted() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let content = vec![7; 300_000];
    let file = id(&setup, &cookie, "..%2F..%2Fa%20b.txt", &content).await;
    assert_eq!(left(&setup).len(), 1);
    let body = json!({"to": "docs@laptop", "text": "", "reply_to": null, "files": [file]});
    let answer = setup.post("/api/send", &cookie, &body.to_string()).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let taken = setup.daemon.world.lock().unwrap().taken.clone();
    assert_eq!(taken, [(".._.._a b.txt".to_owned(), content)]);
    assert!(left(&setup).is_empty());
    let Request::Send { files, .. } = &setup.daemon.asked()[0] else {
        panic!("nothing was sent");
    };
    assert!(files[0].starts_with(setup.folder.path().join("downloads")));
    // It is gone, so it cannot be sent twice.
    let again = setup
        .post("/api/share", &cookie, &json!({"files": [file]}).to_string())
        .await;
    assert_eq!(again.status, 409);
    assert!(again.text().contains("web.unknown_upload"));
}

#[tokio::test]
async fn a_refused_message_keeps_its_files() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let file = id(&setup, &cookie, "a.txt", b"a").await;
    let body = json!({"files": [file]}).to_string();
    setup.daemon.world.lock().unwrap().refuse = Some(Failure {
        code: "a.b".into(),
        message: "m".into(),
        why: "w".into(),
        fix: "f".into(),
    });
    assert_eq!(setup.post("/api/share", &cookie, &body).await.status, 409);
    setup.daemon.world.lock().unwrap().refuse = None;
    assert_eq!(setup.post("/api/share", &cookie, &body).await.status, 204);
    assert!(left(&setup).is_empty());
    let file = id(&setup, &cookie, "b.txt", b"b").await;
    let body = json!({"files": [file]}).to_string();
    assert_eq!(setup.post("/api/discard", &cookie, &body).await.status, 204);
    assert!(left(&setup).is_empty());
}

#[tokio::test]
async fn uploads_belong_to_one_phone_and_end_with_it() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let other = setup.pair().await;
    let file = id(&setup, &cookie, "a.txt", b"a").await;
    let body = json!({"files": [file]}).to_string();
    for path in ["/api/share", "/api/discard"] {
        assert_eq!(setup.post(path, &other, &body).await.status, 409);
    }
    assert_eq!(setup.upload("", "a.txt", b"a").await.status, 401);
    setup.phones.revoke(&"pixel".parse().unwrap()).unwrap();
    // Any use of uploads by another phone cleans up, as does the clock.
    id(&setup, &other, "b.txt", b"b").await;
    assert_eq!(left(&setup).len(), 1);
}

#[tokio::test]
async fn an_upload_ends_when_its_phone_is_revoked() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let host = &setup.host;
    let mut stream = tokio::net::TcpStream::connect(host).await.unwrap();
    let head = format!(
        "POST /api/upload?name=a HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\nContent-Type: application/octet-stream\r\nContent-Length: 1000000\r\n\r\nstart"
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    let limit = Duration::from_secs(5);
    let until = async |count| {
        while left(&setup).len() != count {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(limit, until(1)).await.unwrap();
    setup.phones.revoke(&"pixel".parse().unwrap()).unwrap();
    tokio::time::timeout(limit, until(0)).await.unwrap();
}

#[tokio::test]
async fn unusable_uploads_are_refused_before_anything_is_written() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let host = &setup.host;
    let head = |path: &str, kind: &str, size: &str| {
        format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\nContent-Type: {kind}\r\n{size}\r\nConnection: close\r\n\r\n"
        )
    };
    let raw = "application/octet-stream";
    let length = "Content-Length: 1";
    for (path, kind, size, status) in [
        ("/api/upload?name=a", "text/plain", length, 400),
        ("/api/upload", raw, length, 400),
        ("/api/upload?name=%zz", raw, length, 400),
        ("/api/upload?name=a", raw, "Transfer-Encoding: chunked", 400),
        ("/api/upload?name=a", raw, "Content-Length: 1073741825", 413),
    ] {
        let answer = exchange(host, head(path, kind, size).as_bytes()).await;
        assert_eq!(answer.status, status, "{path} {kind} {size}");
    }
    setup.daemon.world.lock().unwrap().storage.disk_free = 1_000_000;
    let full = setup.upload(&cookie, "a", b"a").await;
    assert_eq!(full.status, 507);
    assert!(full.text().contains("web.no_room"));
    assert!(left(&setup).is_empty());
}
