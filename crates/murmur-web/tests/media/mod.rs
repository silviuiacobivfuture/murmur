//! Sound and video in parts, and nothing else from there. A part of `viewing.rs`.

use murmur_proto::Failure;

use super::common::{
    Setup,
    files::{self, WAVE},
    http::{Answer, exchange},
    setup,
};

pub fn locked() -> Failure {
    Failure {
        code: "control.locked".into(),
        message: "this needs your PIN".into(),
        why: "x".into(),
        fix: "y".into(),
    }
}

fn media(hash: u8) -> String {
    format!("/api/media/{}", format!("{hash:02x}").repeat(32))
}

async fn part(setup: &Setup, path: &str, cookie: &str, range: &str) -> Answer {
    let host = &setup.host;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nRange: {range}\r\nConnection: close\r\n\r\n"
    );
    exchange(host, request.as_bytes()).await
}

pub async fn refused() {
    let setup = setup(0).await;
    for path in [
        media(WAVE),
        "/api/media/upload/".to_owned() + &"07".repeat(16),
    ] {
        for cookie in ["", "murmur=1"] {
            let answer = part(&setup, &path, cookie, "bytes=0-1").await;
            assert_eq!(answer.status, 401, "{path}");
        }
    }
    assert!(setup.daemon.asked().is_empty());
    setup.daemon.world.lock().unwrap().refuse = Some(locked());
    let cookie = setup.pair().await;
    let answer = setup.get(&media(WAVE), &cookie).await;
    assert_eq!(answer.status, 409);
    assert!(answer.text().contains("control.locked"));
    // Nothing of the refused one stays, so the next try asks again.
    setup.daemon.world.lock().unwrap().refuse = None;
    let answer = setup.get(&media(WAVE), &cookie).await;
    assert_eq!(answer.status, 200);
}

pub async fn parts() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let wave = files::file(&[WAVE; 32]).1;
    let size = wave.len();
    let whole = setup.get(&media(WAVE), &cookie).await;
    assert_eq!(whole.status, 200);
    assert_eq!(whole.body, wave);
    for (name, value) in [
        ("content-type", "audio/wav"),
        ("accept-ranges", "bytes"),
        ("x-content-type-options", "nosniff"),
        ("cache-control", "no-store"),
    ] {
        assert_eq!(whole.header(name), Some(value), "{name}");
    }
    for (range, from, until) in [
        ("bytes=0-1", 0, 2),
        ("bytes=100-199", 100, 200),
        ("bytes=-10", size - 10, size),
        ("bytes=16000-99999999", 16_000, size),
    ] {
        let answer = part(&setup, &media(WAVE), &cookie, range).await;
        assert_eq!(answer.status, 206, "{range}");
        assert_eq!(answer.body, wave[from..until], "{range}");
        let said = format!("bytes {from}-{}/{size}", until - 1);
        assert_eq!(answer.header("content-range"), Some(said.as_str()));
    }
    let answer = part(&setup, &media(WAVE), &cookie, "bytes=99999999-").await;
    assert_eq!(answer.status, 416);
    let said = format!("bytes */{size}");
    assert_eq!(answer.header("content-range"), Some(said.as_str()));
    // What is no range gets the whole file.
    let answer = part(&setup, &media(WAVE), &cookie, "bytes=5-2").await;
    assert_eq!((answer.status, answer.body.len()), (200, size));
    // All of them together asked the daemon for one copy.
    let asked = setup.daemon.asked();
    let copies = asked
        .iter()
        .filter(|one| matches!(one, murmur_proto::Request::SaveFile { .. }));
    assert_eq!(copies.count(), 1);
}

pub async fn others() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    // A page with a script, a PDF, and one that only says that it is a sound.
    let answer = setup
        .upload(&cookie, "song.mp3", b"<svg onload='bad()'></svg>")
        .await;
    let id: String = serde_json::from_slice(&answer.body).unwrap();
    for path in [media(0xab), media(0xa1), format!("/api/media/upload/{id}")] {
        let answer = setup.get(&path, &cookie).await;
        assert_eq!(answer.status, 422, "{path}");
        assert_eq!(answer.header("content-type"), Some("application/json"));
        assert!(answer.text().contains("view.unreadable"));
    }
    for path in [
        "/api/media/",
        "/api/media/../../etc/passwd",
        "/api/media/upload/xyz",
        "/api/media/a1a1",
    ] {
        let answer = setup.get(path, &cookie).await;
        assert_eq!(answer.status, 400, "{path}");
    }
    // The upload of another phone.
    let other = setup.pair().await;
    let answer = setup.get(&format!("/api/media/upload/{id}"), &other).await;
    assert_eq!(answer.status, 409);
    // The page may play what is from here, and nothing else.
    let policy = setup.get("/", "").await;
    let policy = policy.header("content-security-policy").unwrap().to_owned();
    assert!(policy.contains("media-src 'self';"), "{policy}");
}
