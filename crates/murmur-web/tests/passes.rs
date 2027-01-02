//! How a device gets in that signed in on another machine.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    net::IpAddr,
    sync::{Arc, Mutex},
};

use common::{Setup, http::*, setup_with};
use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{PhoneId, Request};
use murmur_web::{Book, Found, Given, Ticket, hash_of, mark_of, new_code, seal_of};

const PIXEL: PhoneId = PhoneId([1; 16]);
const GIVEN: Given = Given {
    by: MachineId([1; 32]),
    at: Timestamp {
        millis: 1,
        counter: 0,
    },
};

/// Stands in for the log, with one pass.
#[derive(Default)]
struct Log {
    hash: [u8; 32],
    is_used: Mutex<bool>,
    joined: Mutex<Vec<(PhoneId, Label)>>,
    signed_in: Mutex<Vec<(PhoneId, Label, IpAddr)>>,
    /// Nothing can be written.
    is_full: bool,
}

impl Book for Log {
    fn redeem(&self, hash: [u8; 32]) -> Result<Option<Ticket>, String> {
        let is_good = hash == self.hash;
        let is_first = is_good && !std::mem::replace(&mut *self.is_used.lock().unwrap(), true);
        Ok(is_first.then(|| Ticket {
            phone: PIXEL,
            name: Some("pixel".parse().unwrap()),
            given: GIVEN,
        }))
    }
    fn find(&self, beginning: [u8; 16]) -> Option<Found> {
        (self.hash[..16] == beginning).then(|| Found {
            hash: self.hash,
            is_good: !*self.is_used.lock().unwrap(),
        })
    }
    fn names(&self) -> Vec<Label> {
        vec!["pixel".parse().unwrap()]
    }
    fn join(&self, phone: PhoneId, name: &Label) -> Result<(), String> {
        self.joined.lock().unwrap().push((phone, name.clone()));
        Ok(())
    }
    fn signed_in(&self, phone: PhoneId, name: &Label, from: IpAddr) -> Result<(), String> {
        if self.is_full {
            return Err("the disk is full".into());
        }
        let new = (phone, name.clone(), from);
        self.signed_in.lock().unwrap().push(new);
        Ok(())
    }
}

async fn with_pass() -> (Setup, Arc<Log>, String) {
    let (code, hash) = new_code().unwrap();
    let log = Arc::new(Log {
        hash,
        ..Log::default()
    });
    let setup = setup_with(0, Some(log.clone())).await;
    (setup, log, code.0)
}

fn pass(code: &str) -> String {
    format!(r#"{{"pass":"{code}"}}"#)
}

#[tokio::test]
async fn a_pass_buys_one_cookie_and_only_for_the_page_itself() {
    let (setup, log, code) = with_pass().await;
    let host = &setup.host;
    // The link of another site leads here, but its scripts and forms get nothing.
    for origin in [None, Some("null"), Some("http://evil.example")] {
        let body = pass(&code);
        let refused = setup.post_from(host, origin, "/api/enter", "", &body);
        assert_eq!(refused.await.status, 403);
    }
    // Never in an address, which ends up in histories.
    let asked = setup.get(&format!("/api/enter?pass={code}"), "").await;
    assert_eq!(asked.status, 401);
    assert!(!*log.is_used.lock().unwrap());

    // Two tabs at once.
    let body = pass(&code);
    let enter = || setup.post("/api/enter", "", &body);
    let (one, two) = tokio::join!(enter(), enter());
    let (good, bad) = match one.status {
        200 => (one, two),
        _ => (two, one),
    };
    assert_eq!((good.status, bad.status), (200, 403));
    assert!(bad.text().contains("web.bad_pass"));
    let cookie = good.header("set-cookie").unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    assert!(!cookie.contains(&code) && !good.text().contains(&code));
    let cookie = cookie.split(';').next().unwrap();
    assert_eq!(setup.get("/api/status", cookie).await.status, 200);
    assert_eq!(setup.phones.list()[0].id, Some(PIXEL));
}

#[tokio::test]
async fn whoever_guesses_a_pass_is_slowed_down() {
    let (setup, _, code) = with_pass().await;
    for _ in 0..10 {
        let guess = setup.post("/api/enter", "", &pass(&"0".repeat(64))).await;
        assert_eq!(guess.status, 403);
    }
    let late = setup.post("/api/enter", "", &pass(&code)).await;
    assert_eq!(late.status, 429);
}

#[tokio::test]
async fn a_phone_that_signed_in_here_as_well_keeps_its_cookie() {
    let (setup, log, code) = with_pass().await;
    let cookie = setup.pair().await;
    let before = setup.phones.list()[0].clone();
    assert_eq!(before.name.as_str(), "pixel-2", "the name is taken");
    let entered = setup.post("/api/enter", &cookie, &pass(&code)).await;
    assert_eq!(entered.status, 200);
    assert!(entered.header("set-cookie").is_none());
    assert_eq!(setup.get("/api/status", &cookie).await.status, 200);
    let joined = log.joined.lock().unwrap().clone();
    assert_eq!(joined, [(before.id.unwrap(), "pixel".parse().unwrap())]);
    assert_eq!(setup.phones.list()[0].name.as_str(), "pixel");
}

#[tokio::test]
async fn other_pages_learn_where_the_page_is_only_with_a_pass() {
    let (setup, log, code) = with_pass().await;
    let mark = mark_of(log.hash);
    assert_eq!(hash_of(&mark), Some(log.hash));
    let ask = async |question: &str| {
        let host = &setup.host;
        let request = format!(
            "GET /api/here{question} HTTP/1.1\r\nHost: {host}\r\n\
             Origin: http://100.64.0.1:47801\r\nConnection: close\r\n\r\n"
        );
        exchange(host, request.as_bytes()).await
    };
    let found = ask(&format!("?pass={}", &mark[..32])).await;
    assert_eq!(found.status, 200);
    assert_eq!(found.header("access-control-allow-origin"), Some("*"));
    let expected = format!(
        r#"{{"seal":"{}","good":true}}"#,
        seal_of(log.hash, &setup.host)
    );
    assert_eq!(found.text(), expected);
    // It is of no use to somebody who has another address and passes this on.
    let other = seal_of(log.hash, "http://100.64.0.9:47801/");
    assert_ne!(other, seal_of(log.hash, &setup.host));
    assert_eq!(other, seal_of(log.hash, "100.64.0.9:47801"));
    assert_eq!(
        seal_of(log.hash, "http://Desk:80/"),
        seal_of(log.hash, "desk")
    );
    setup.post("/api/enter", "", &pass(&code)).await;
    let spent = ask(&format!("?pass={}", &mark[..32])).await;
    assert!(spent.text().contains(r#""good":false"#));

    let wrong = [
        String::new(),
        "?pass=".into(),
        format!("?pass={}", "0".repeat(32)),
        format!("?pass={mark}"),
        format!("?pass={}", &mark[32..]),
    ];
    for question in wrong {
        let refused = ask(&question).await;
        assert_eq!(refused.status, 404, "{question}");
        // So its page cannot even tell that murmur is here.
        assert_eq!(refused.header("access-control-allow-origin"), None);
    }
    let rebound = format!(
        "GET /api/here?pass={} HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n",
        &mark[..32]
    );
    assert_eq!(exchange(&setup.host, rebound.as_bytes()).await.status, 403);
}

/// All machines hear of a new device. A pass is no password, and a password no pass.
#[tokio::test]
async fn a_sign_in_is_told_and_a_pass_is_no_password() {
    let (setup, log, code) = with_pass().await;
    assert_eq!(setup.type_in(&code).await.status, 409);
    let typed = pass(common::nets::PASSWORD);
    assert_eq!(setup.post("/api/enter", "", &typed).await.status, 403);
    assert!(log.signed_in.lock().unwrap().is_empty());
    assert!(setup.phones.list().is_empty());

    setup.pair().await;
    let phone = setup.phones.list().remove(0);
    assert_eq!(phone.name.as_str(), "pixel-2", "the name is taken");
    let from = "127.0.0.1".parse().unwrap();
    let told = log.signed_in.lock().unwrap().clone();
    assert_eq!(told, [(phone.id.unwrap(), phone.name, from)]);
}

/// Nobody gets in without the Human hearing of it.
#[tokio::test]
async fn a_sign_in_that_cannot_be_told_does_not_count() {
    let log = Arc::new(Log {
        is_full: true,
        ..Log::default()
    });
    let setup = setup_with(0, Some(log)).await;
    let refused = setup.type_in(common::nets::PASSWORD).await;
    assert!(refused.status >= 500, "{}", refused.text());
    assert!(refused.header("set-cookie").is_none());
    assert!(setup.phones.list().is_empty());
}

#[tokio::test]
async fn the_cookie_says_which_phone_gets_passes() {
    let (setup, _, _) = with_pass().await;
    let cookie = setup.pair().await;
    let body = r#"{"held":["aa"]}"#;
    assert_eq!(setup.post("/api/passes", "", body).await.status, 401);
    let named = r#"{"held":[],"phone":"pixel"}"#;
    assert_eq!(setup.post("/api/passes", &cookie, named).await.status, 400);
    assert!(setup.daemon.asked().is_empty());
    let passes = setup.post("/api/passes", &cookie, body).await;
    assert_eq!(passes.status, 200);
    assert_eq!(passes.header("cache-control"), Some("no-store"));
    let phone = setup.phones.list()[0].id.unwrap();
    let held = vec!["aa".to_owned()];
    let asked = Request::PhonePasses { phone, held };
    assert_eq!(setup.daemon.asked(), [asked]);
}

/// A browser opens the page from what it kept, also while the computer is down.
#[tokio::test]
async fn the_page_is_kept_and_names_its_version() {
    let (setup, _, _) = with_pass().await;
    let page = setup.get("/", "").await;
    let kept = Some("private, max-age=31536000");
    assert_eq!(page.header("cache-control"), kept);
    let policy = page.header("content-security-policy").unwrap();
    assert!(policy.contains("connect-src 'self' http://*:47801 https://*:47801;"));
    let text = page.text();
    let version = text.split("/page.js?v=").nth(1).unwrap();
    let version = version.split('"').next().unwrap();
    assert_eq!(page.header("x-murmur-page"), Some(version));
    for name in ["page.js", "page.css"] {
        assert!(text.contains(&format!("/{name}?v={version}")));
        let get = async |query: &str| setup.get(&format!("/{name}{query}"), "").await;
        let this = get(&format!("?v={version}")).await;
        assert_eq!(this.header("cache-control"), kept);
        // One of another version must not be taken for this one.
        for other in ["", "?v=0"] {
            let other = get(other).await;
            assert_eq!(other.header("cache-control"), Some("private, no-cache"));
        }
    }
    let status = setup.get("/api/status", "").await;
    assert_eq!(status.header("x-murmur-page"), Some(version));
    assert_eq!(status.header("cache-control"), Some("no-store"));
}
