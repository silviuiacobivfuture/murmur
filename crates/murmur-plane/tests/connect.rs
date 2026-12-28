//! Finding out what is at an address, and what a server can do wrong.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{
    io::Write,
    net::TcpListener,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use common::{Fake, Fault, answer, id, quick, request};
use murmur_core::Diagnostic;
use murmur_plane::{Address, Api, ApiKey, Limits, Plane, PlaneError};

fn code(error: &PlaneError) -> &'static str {
    error.code()
}

#[test]
fn a_plane_is_recognised() {
    let fake = Fake::start();
    let server = fake.plane().check().unwrap();
    assert_eq!(server.api, Api::V1);
    assert_eq!(server.version.as_deref(), Some("1.4.1"));
    assert_eq!(server.edition.as_deref(), Some("PLANE_COMMUNITY"));
    assert_eq!((server.me.id, server.me.name.as_str()), (id(10), "ana"));
    let keys: Vec<_> = fake.seen().iter().map(|one| one.key.is_some()).collect();
    assert_eq!(keys, [false, false, true]);
}

#[test]
fn a_wrong_key_and_a_wrong_workspace_are_told_apart() {
    let fake = Fake::start();
    fake.plane().workspace("team").unwrap().check().unwrap();
    let other = fake.plane().workspace("other").unwrap();
    assert_eq!(other.check(), Err(PlaneError::NoWorkspace("other".into())));
    let address = Address::parse(&fake.address).unwrap();
    let wrong = Plane::with(address, ApiKey::new("wrong").unwrap(), None, quick()).unwrap();
    assert_eq!(wrong.check(), Err(PlaneError::WrongKey));
    let team = wrong.workspace("team").unwrap();
    assert_eq!(team.check(), Err(PlaneError::WrongKey));
    assert!(wrong.workspace("../users").is_err());
}

#[test]
fn other_servers_do_not_get_the_key() {
    let fake = Fake::start();
    let page = "<!doctype html><title>Router</title>";
    for _ in 0..3 {
        fake.only("GET", "200 OK", "", page);
    }
    assert_eq!(code(&fake.plane().check().unwrap_err()), "plane.not_plane");
    assert!(fake.seen().iter().all(|one| one.key.is_none()));
}

#[test]
fn versions_that_do_not_fit_are_named() {
    let fake = Fake::start();
    let old = r#"{"instance": {"edition": "PLANE_COMMUNITY", "current_version": "1.2.3"}}"#;
    fake.only("GET", "200 OK", "", old);
    let error = fake.plane().check().unwrap_err();
    assert_eq!(code(&error), "plane.too_old");
    assert!(error.to_string().contains("1.2.3"));

    fake.only("GET", "404 X", "", "{}");
    fake.only("GET", "404 X", "", "{}");
    fake.only("GET", "401 X", "", r#"{"code": "unauthorized"}"#);
    assert_eq!(fake.plane().check(), Err(PlaneError::OnlyV2));
}

#[test]
fn the_key_does_not_follow_a_redirect() {
    let (fake, other) = (Fake::start(), Fake::start());
    let to = format!("location: {}/x?key=1\r\n", other.address);
    fake.only("GET", "302 Found", &to, "");
    let error = fake.plane().me().unwrap_err();
    assert_eq!(code(&error), "plane.redirect");
    assert!(error.why().contains(&format!("{}/x;", other.address)));
    // The check meets it before the key is sent at all.
    fake.only("GET", "308 X", &to, "");
    assert_eq!(code(&fake.plane().check().unwrap_err()), "plane.redirect");
    fake.only("POST", "307 X", &to, "");
    let error = fake.project().create_label("a", "#000000").unwrap_err();
    assert_eq!(code(&error), "plane.redirect");
    assert!(other.seen().is_empty());
}

#[test]
fn nobody_there() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let address = Address::parse(&format!("http://{port}")).unwrap();
    let plane = Plane::with(address, ApiKey::new("k1").unwrap(), None, quick()).unwrap();
    assert_eq!(code(&plane.check().unwrap_err()), "plane.unreachable");
    // Nothing arrived, so a change is not in doubt.
    let project = plane.workspace("team").unwrap().project(id(1));
    let error = project.create_label("a", "#000000").unwrap_err();
    assert_eq!(code(&error), "plane.unreachable");
}

#[test]
fn slow_servers_are_given_up() {
    let fake = Fake::start();
    let limits = Limits {
        answer: Duration::from_millis(200),
        ..quick()
    };
    for _ in 0..3 {
        fake.fault("GET", Fault::Slow(Duration::from_secs(3)));
    }
    let start = Instant::now();
    let error = fake.plane_with(limits).me().unwrap_err();
    assert_eq!(code(&error), "plane.timeout");
    assert!(start.elapsed() < Duration::from_secs(2));
}

/// Each byte comes in time, but the whole answer never would.
#[test]
fn a_trickle_is_given_up() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Address::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            thread::spawn(move || {
                request(&mut stream);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 9999\r\n\r\n");
                while stream.write_all(b" ").is_ok() {
                    thread::sleep(Duration::from_millis(20));
                }
            });
        }
    });
    let limits = Limits {
        answer: Duration::from_millis(300),
        ..quick()
    };
    let plane = Plane::with(address, ApiKey::new("k2").unwrap(), None, limits).unwrap();
    assert_eq!(code(&plane.me().unwrap_err()), "plane.timeout");
}

#[test]
fn broken_answers_are_errors_and_hide_the_key() {
    let fake = Fake::start();
    let plane = fake.plane();
    for body in ["", "[]", "{\"id\": 5}", "{\"id\": \"../x\"}", "<html>"] {
        fake.only("GET", "200 OK", "", body);
        assert_eq!(code(&plane.me().unwrap_err()), "plane.broken", "{body}");
    }
    // Shorter than announced: read again.
    let cut = "HTTP/1.1 200 OK\r\ncontent-length: 500\r\n\r\n{\"id\"";
    fake.fault("GET", Fault::Only(cut.into()));
    plane.me().unwrap();
    // Trouble that passes, and trouble that stays.
    fake.only("GET", "503 X", "", "");
    plane.me().unwrap();
    for _ in 0..3 {
        fake.only("GET", "500 X", "", "");
    }
    assert_eq!(plane.me(), Err(PlaneError::Server { status: 500 }));
    let told = format!(
        r#"{{"name": ["bad {} \u001b[2J"], "error": "no"}}"#,
        fake.key
    );
    fake.only("GET", "400 X", "", &told);
    let error = plane.me().unwrap_err();
    assert_eq!(error.why(), "no; name: bad (key)  [2J");
    assert!(!format!("{plane:?}{error:?}").contains(&fake.key));
}

#[test]
fn answers_have_a_largest_size() {
    let fake = Fake::start();
    let limits = Limits {
        bytes: 1000,
        ..quick()
    };
    fake.only("GET", "200 OK", "", &" ".repeat(1001));
    let error = fake.plane_with(limits).me().unwrap_err();
    assert_eq!(error, PlaneError::TooLarge { limit: 1000 });
}

#[test]
fn too_many_requests_wait_for_their_turn() {
    let fake = Fake::start();
    let wait = "retry-after: 1\r\n";
    fake.only("GET", "429 X", wait, "{}");
    let start = Instant::now();
    fake.plane().me().unwrap();
    assert!(start.elapsed() >= Duration::from_millis(900));
    // A refused change had no effect, so it is sent again.
    fake.only("POST", "429 X", wait, "{}");
    let label = fake.project().create_label("a", "#000000").unwrap();
    assert!(label.is_new);
    // Whoever has no time gets an error instead.
    let limits = Limits {
        patience: Duration::from_secs(3),
        ..quick()
    };
    fake.only("GET", "429 X", "retry-after: 30\r\n", "{}");
    let error = fake.plane_with(limits).me().unwrap_err();
    assert!(matches!(error, PlaneError::RateLimit { seconds: 29..=31 }));
}

#[test]
fn the_last_allowed_request_is_noticed() {
    let fake = Fake::start();
    let limits = Limits {
        patience: Duration::ZERO,
        ..quick()
    };
    let me = format!(r#"{{"id": "{}"}}"#, id(10));
    fake.only("GET", "200 OK", "x-ratelimit-remaining: 0\r\n", &me);
    fake.plane_with(limits).me().unwrap();
    fake.seen();
    let error = fake.plane_with(limits).me().unwrap_err();
    assert_eq!(code(&error), "plane.rate_limit");
    assert_eq!(fake.count("GET"), 0);
}

#[test]
fn an_authority_of_ones_own_is_trusted_only_if_given() {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};

    let authority = include_bytes!("common/authority.pem");
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let chain = CertificateDer::from_pem_slice(include_bytes!("common/server.pem")).unwrap();
    let key = PrivateKeyDer::from_pem_slice(include_bytes!("common/server.key")).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![chain], key)
        .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("https://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for tcp in listener.incoming().map_while(Result::ok) {
            let tls = rustls::ServerConnection::new(config.clone()).unwrap();
            let mut stream = rustls::StreamOwned::new(tls, tcp);
            if request(&mut stream).is_some() {
                let me = format!(r#"{{"id": "{}"}}"#, id(10));
                let _ = stream.write_all(answer("200 OK", "", &me).as_bytes());
                stream.conn.send_close_notify();
                let _ = stream.flush();
            }
        }
    });
    let address = Address::parse(&address).unwrap();
    let key = ApiKey::new("k3").unwrap();
    let with = |authority| Plane::with(address.clone(), key.clone(), authority, quick()).unwrap();
    assert_eq!(with(Some(authority)).me().unwrap().id, id(10));
    let project = with(None).workspace("team").unwrap().project(id(1));
    let error = project.create_label("a", "#000000").unwrap_err();
    assert_eq!(code(&error), "plane.certificate", "{error:?}");
}
