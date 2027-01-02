//! What a signed-in phone can and cannot ask for.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use common::{data, http::*, setup};
use murmur_core::{Policy, Popups};
use murmur_proto::{Activity, Failure, Request, Scope, Sender, TaskAsk};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;

#[tokio::test]
async fn allowed_requests_reach_the_daemon_as_the_user() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let message = json!({"author": vec![2; 32], "sequence": 41});
    for (path, body, status) in [
        ("decide", json!({"message": message, "allow": true}), 204),
        (
            "policy",
            json!({"scope": {"agent": {"agent": "docs", "machine": "laptop"}}, "policy": "inbox"}),
            204,
        ),
        (
            "policy",
            json!({"scope": {"machine": "laptop"}, "policy": null}),
            204,
        ),
        (
            "send",
            json!({"to": "@shop", "text": "hi", "reply_to": null, "together": true}),
            200,
        ),
        (
            "machine",
            json!({"machine": "laptop", "name": "notebook"}),
            204,
        ),
        (
            "dismiss",
            json!({"agent": {"agent": "docs", "machine": "notebook"}}),
            204,
        ),
    ] {
        let answer = setup
            .post(&format!("/api/{path}"), &cookie, &body.to_string())
            .await;
        assert_eq!(answer.status, status, "{path}: {}", answer.text());
    }
    let asked = setup.daemon.asked();
    assert!(matches!(asked[0], Request::Decide { allow: true, .. }));
    assert_eq!(
        asked[1],
        Request::SetPolicy {
            scope: Scope::Agent("docs@laptop".parse().unwrap()),
            policy: Some(Policy::Inbox),
        }
    );
    assert_eq!(
        asked[3],
        Request::Send {
            from: Sender::User,
            to: "@shop".parse().unwrap(),
            text: "hi".into(),
            files: Vec::new(),
            reply_to: None,
            next: String::new(),
            together: true,
            why: String::new()
        }
    );
    assert!(matches!(asked[5], Request::DismissAgent { .. }));
}

#[tokio::test]
async fn a_phone_can_ask_for_the_way_of_work() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    for body in [
        json!({"ask": "flow", "project": "SHOP"}),
        json!({"ask": "flow"}),
    ] {
        let answer = setup
            .post("/api/asks/task", &cookie, &body.to_string())
            .await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(answer.text().contains("projects"), "{}", answer.text());
    }
    let flow = |project: Option<&str>| {
        let project = project.map(Into::into);
        Request::Task(TaskAsk::Flow { project })
    };
    assert_eq!(setup.daemon.asked(), [flow(Some("SHOP")), flow(None)]);
}

#[tokio::test]
async fn agents_can_be_steered_from_the_page() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let message = json!({"author": vec![2; 32], "sequence": 41});
    let agent = json!({"agent": {"agent": "docs", "machine": "laptop"}});
    for (path, body) in [
        (
            "decide",
            json!({"message": message, "allow": false, "note": "Use main"}),
        ),
        ("restart", agent),
        ("update", json!({"machines": ["laptop"]})),
        ("update", json!({"machines": []})),
        ("popups", json!({"popups": "off"})),
        ("paste", json!({"resume": true})),
        ("sending", json!({"fast": true})),
        ("clip", json!({"text": "https://shop.example"})),
        // Without a word about it, agents keep asking.
        (
            "send",
            json!({"to": "docs@laptop", "text": "hi", "reply_to": message}),
        ),
        ("asks/clip", json!({"ask": "clear"})),
    ] {
        let answer = setup
            .post(&format!("/api/{path}"), &cookie, &body.to_string())
            .await;
        assert!(answer.status < 300, "{path}: {}", answer.text());
    }
    let asked = setup.daemon.asked();
    let docs = || "docs@laptop".parse().unwrap();
    assert!(matches!(&asked[0], Request::Decide { allow: false, note, .. } if note == "Use main"));
    assert_eq!(asked[1], Request::RestartAgent { agent: docs() });
    let machines = vec!["laptop".parse().unwrap()];
    assert_eq!(asked[2], Request::Update { machines });
    let machines = Vec::new();
    assert_eq!(asked[3], Request::Update { machines });
    let popups = Popups::Off;
    assert_eq!(asked[4], Request::SetPopups { popups });
    assert_eq!(asked[5], Request::ContinuePaste);
    assert_eq!(asked[6], Request::SetFastSending { enabled: true });
    let text = "https://shop.example".into();
    assert_eq!(asked[7], Request::CopyText { text });
    assert!(matches!(
        asked[8],
        Request::Send {
            together: false,
            reply_to: Some(_),
            ..
        }
    ));
    assert_eq!(asked[10], Request::Clip(murmur_proto::ClipAsk::Clear));
}

#[tokio::test]
async fn everything_else_is_refused_even_when_paired() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    for path in [
        "remove_machine",
        "change_password",
        "create_room",
        "pair_phone",
        "pair",
        "pairing",
        "role",
        "answer",
        "order",
        "page_sign_in",
        "revoke_phone",
        "set_web",
        "save_file",
        "copy_text",
        "copy",
        "reset_pin",
        "file",
        "enable_agent",
        "team",
        "orchestrator",
        // Nobody chooses, starts or replaces a lead.
        "lead",
        "start",
        "wait",
        "session",
        "asks/team",
        "subscribe",
        "status",
        "",
        "../api/send",
        "send/",
    ] {
        let answer = setup.post(&format!("/api/{path}"), &cookie, "{}").await;
        assert_eq!(answer.status, 404, "{path}");
        assert!(answer.text().contains("web.not_offered"));
    }
    // A raw daemon request, or extra fields, sent to paths that do exist.
    let smuggled = [
        json!({"request": "leave"}),
        json!({"request": "remove_machine", "machine": "laptop"}),
        json!({"to": "docs@laptop", "text": "x", "reply_to": null, "files": ["/etc/passwd"]}),
        json!({"to": "docs@laptop", "text": "x", "reply_to": null, "from": {"agent": "docs"}}),
        json!({"agent": {"agent": "docs", "machine": "laptop"}, "request": "leave"}),
    ];
    for path in [
        "decide", "policy", "send", "machine", "dismiss", "share", "discard", "remove", "revoke",
        "page", "limits", "space", "sending", "web", "unlock", "lock", "pin",
    ] {
        for body in &smuggled {
            let answer = setup
                .post(&format!("/api/{path}"), &cookie, &body.to_string())
                .await;
            assert_eq!(answer.status, 400, "{path} {body}");
        }
    }
    let host = &setup.host;
    for method in ["PUT", "DELETE", "OPTIONS"] {
        let request = format!(
            "{method} /api/status HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"
        );
        assert_eq!(exchange(host, request.as_bytes()).await.status, 404);
    }
    let form = format!(
        "POST /api/send HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    assert_eq!(exchange(host, form.as_bytes()).await.status, 400);
    assert!(setup.daemon.asked().is_empty());
}

#[tokio::test]
async fn long_bodies_are_refused_however_they_are_sent() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let long = "x".repeat(65 * 1024);
    let declared = setup.post("/api/policy", &cookie, &long).await;
    assert_eq!(declared.status, 413);
    // A message may be longer.
    let message = json!({"to": "docs@laptop", "text": "x".repeat(500 * 1024), "reply_to": null});
    let message = message.to_string();
    assert_eq!(setup.post("/api/send", &cookie, &message).await.status, 200);
    let long = "x".repeat(1025 * 1024);
    let host = &setup.host;
    let chunked = format!(
        "POST /api/send HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{long}\r\n0\r\n\r\n",
        long.len()
    );
    assert_eq!(exchange(host, chunked.as_bytes()).await.status, 413);
}

#[tokio::test]
async fn status_and_history_are_passed_on() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let overview: Value =
        serde_json::from_slice(&setup.get("/api/status", &cookie).await.body).unwrap();
    assert_eq!(overview["status"]["session"], "home");
    assert!(overview["now"].as_u64().unwrap() > 0);

    setup.daemon.world.lock().unwrap().history.insert(
        0,
        data::message(
            999,
            (1, "station", ""),
            (3, "docs@laptop"),
            0,
            &"é".repeat(9000),
        ),
    );
    let page = setup.get("/api/history?limit=2", &cookie).await;
    let items: Vec<murmur_proto::Item> = serde_json::from_slice(&page.body).unwrap();
    assert_eq!(items.len(), 2);
    assert!(page.body.len() < 12_000);
    let cut: Value = serde_json::from_slice(&page.body).unwrap();
    assert_eq!(cut[0]["cut"], true);
    assert_eq!(cut[1].get("cut"), None);
    let whole = |sequence| {
        let time = items[0].timestamp;
        let author = "01".repeat(32);
        format!(
            "/api/item?id={author}.{sequence}&at={}.{}",
            time.millis, time.counter
        )
    };
    let one: murmur_proto::Item =
        serde_json::from_slice(&setup.get(&whole(999), &cookie).await.body).unwrap();
    let murmur_proto::Event::Message(message) = one.event else {
        panic!("not a message");
    };
    assert_eq!(message.text, "é".repeat(9000));
    assert_eq!(setup.get(&whole(998), &cookie).await.status, 404);
    assert_eq!(
        setup.get("/api/history?before=x", &cookie).await.status,
        400
    );
}

#[tokio::test]
async fn live_updates_arrive_and_problems_are_remembered() {
    let mut setup = setup(0).await;
    let cookie = setup.pair().await;
    let mut stream = setup.stream(&cookie).await;
    let failure = Failure {
        code: "net.lost".into(),
        message: "studio stopped answering".into(),
        why: "w".into(),
        fix: "f".into(),
    };
    setup.daemon.tell(Activity::Problem(failure));
    read_until(&mut stream, "studio stopped answering").await;
    let status = setup.get("/api/status", &cookie).await.text();
    assert!(status.contains("net.lost"));

    setup.daemon.pause().await;
    read_until(&mut stream, "daemon_lost").await;
    let answer = setup.get("/api/status", &cookie).await;
    assert_eq!(answer.status, 503);
    assert!(answer.text().contains("daemon.not_running"));
    setup.daemon.resume().await;
    read_until(&mut stream, "status_changed").await;
}

#[tokio::test]
async fn pictures_are_small_copies_for_paired_devices_only() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let picture = format!("/api/picture/{}/144", "07".repeat(32));
    assert_eq!(setup.get(&picture, "").await.status, 401);
    let answer = setup.get(&picture, &cookie).await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), Some("image/png"));
    assert!(answer.body.starts_with(b"\x89PNG"));
    // Not a picture, whatever the sender called it.
    let other = format!("/api/picture/{}/144", "08".repeat(32));
    assert_eq!(setup.get(&other, &cookie).await.status, 404);
    for bad in [
        "07/144",
        "x",
        &"07".repeat(32),
        &format!("{}/99999999", "07".repeat(32)),
    ] {
        let answer = setup.get(&format!("/api/picture/{bad}"), &cookie).await;
        assert_eq!(answer.status, 400, "{bad}");
    }
}

#[tokio::test]
async fn files_are_downloads_that_a_browser_will_not_open() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let file = format!("/api/file/{}", "ab".repeat(32));
    let answer = setup.get(&file, &cookie).await;
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(
        answer.header("content-disposition"),
        Some("attachment; filename*=UTF-8''bench%20results%20%3C1%3E.html")
    );
    assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(answer.body, common::files::file(&data::LOG_HASH).1);
    let folder = setup.folder.path().join("downloads");
    // The last bytes can arrive just before the copy is deleted.
    let deleted = async {
        while std::fs::read_dir(&folder).unwrap().count() > 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let limit = Duration::from_secs(5);
    let deleted = tokio::time::timeout(limit, deleted).await;
    deleted.expect("the copy was left behind");

    for bad in ["../../etc/passwd", "ab", "%2e%2e"] {
        let answer = setup.get(&format!("/api/file/{bad}"), &cookie).await;
        assert_eq!(answer.status, 400, "{bad}");
    }
}

#[tokio::test]
async fn a_revoked_phone_does_not_get_the_rest_of_a_file() {
    let setup = setup(0).await;
    // Larger than the socket buffers, so that the download has to wait.
    let cookie = setup.pair().await;
    let host = &setup.host;
    let mut stream = tokio::net::TcpStream::connect(host).await.unwrap();
    let request = format!(
        "GET /api/file/{} HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n",
        "cd".repeat(32)
    );
    tokio::io::AsyncWriteExt::write_all(&mut stream, request.as_bytes())
        .await
        .unwrap();
    read_until(&mut stream, "\r\n\r\n").await;
    setup.phones.revoke(&"pixel".parse().unwrap()).unwrap();
    let mut rest = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut rest))
        .await
        .unwrap();
    assert!(rest.len() < data::LARGE, "{} bytes arrived", rest.len());
}
