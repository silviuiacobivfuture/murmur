//! The web page of a real daemon, used over HTTP as a phone would.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Addresses, Machine, PASSWORD};
use murmur_core::{Policy, PolicySource};
use murmur_proto::{Reply, Request, Scope, Secret};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

/// Returns the status code and the whole answer.
async fn http(host: &str, method: &str, path: &str, cookie: &str, body: &str) -> (u16, String) {
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
         Cookie: {cookie}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(host).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let code = answer.split(' ').nth(1).unwrap().parse().unwrap();
    (code, answer)
}

fn host(url: &str) -> String {
    url["http://".len()..].split('/').next().unwrap().to_owned()
}

fn port(host: &str) -> &str {
    host.rsplit(':').next().unwrap()
}

async fn page(machine: &Machine) -> String {
    let status = machine.until("page on", |s| s.web.is_some()).await;
    host(&status.web.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paired_phone_controls_the_room_until_revoked() {
    let mut machine = Machine::start(&Addresses::default()).await;
    let turn_on = || Request::SetWeb { enabled: true };
    assert_eq!(machine.code(turn_on()).await, "room.none");
    machine.create("alpha").await;
    machine.enable("sa", "One").await;
    // The first machine has it from the start.
    machine
        .ask(Request::SetWeb { enabled: false })
        .await
        .unwrap();
    assert_eq!(machine.code(Request::PairPhone).await, "web.off");
    machine.ask(turn_on()).await.unwrap();
    machine
        .ask(turn_on())
        .await
        .expect("harmless when it is on");
    let Reply::PairCode { url, .. } = machine.ask(Request::PairPhone).await.unwrap() else {
        panic!("no code");
    };
    let first = page(&machine).await;
    assert_eq!(host(&url), first);
    let code = url.split_once("#pair=").unwrap().1;
    let body = format!(r#"{{"code":"{code}","name":"pixel"}}"#);
    let (status, answer) = http(&first, "POST", "/api/pair", "", &body).await;
    assert_eq!(status, 200, "{answer}");
    let cookie = answer
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .and_then(|cookie| cookie.split(';').next())
        .unwrap()
        .to_owned();

    // The PIN stops local programs. A phone that the Human paired needs it only to
    // let more pass, since whoever holds the phone could do that.
    let pin = Request::SetPin {
        current: None,
        new: Some(Secret("4071".into())),
        password: common::password(),
    };
    machine.ask(pin).await.unwrap();
    let scope = Scope::Agent("one@alpha".parse().unwrap());
    let auto = Request::SetPolicy {
        scope,
        policy: Some(Policy::Auto),
    };
    assert_eq!(machine.code(auto).await, "control.locked");
    assert_eq!(machine.code(Request::PairPhone).await, "control.locked");
    let change = r#"{"scope":{"agent":{"agent":"one","machine":"alpha"}},"policy":"auto"}"#;
    let (status, answer) = http(&first, "POST", "/api/policy", "", change).await;
    assert_eq!(status, 401, "{answer}");
    let stricter = change.replace("auto", "block");
    let (status, answer) = http(&first, "POST", "/api/policy", &cookie, &stricter).await;
    assert_eq!(status, 204, "{answer}");
    let (status, answer) = http(&first, "POST", "/api/policy", &cookie, change).await;
    assert_eq!(status, 409, "{answer}");
    assert!(answer.contains("control.locked"), "{answer}");
    let pin = r#"{"pin":"4071"}"#;
    let (status, answer) = http(&first, "POST", "/api/unlock", &cookie, pin).await;
    assert_eq!(status, 204, "{answer}");
    let (status, answer) = http(&first, "POST", "/api/policy", &cookie, change).await;
    assert_eq!(status, 204, "{answer}");
    let policy = machine.status().await.machines[0].agents[0].policy;
    assert_eq!(
        (policy.policy, policy.source),
        (Policy::Auto, PolicySource::Agent)
    );

    // To send somebody away, even that is not enough. The PIN was given.
    for (password, code) in [
        ("", "login.password"),
        (r#","password":"a guess""#, "pair.rejected"),
        // It is right, and the machine is another question.
        (r#","password":"correct horse battery""#, "machine."),
        ("", "login.password"),
    ] {
        for (path, body) in [
            ("remove", r#"{"machine":"far""#),
            ("exclude", r#"{"human":"bob""#),
        ] {
            let path = format!("/api/{path}");
            let body = format!("{body}{password}}}");
            let (status, answer) = http(&first, "POST", &path, &cookie, &body).await;
            assert_ne!(status, 204, "{answer}");
            let is_right = code == "machine." && !answer.contains("login.");
            assert!(is_right || answer.contains(code), "{path}: {answer}");
        }
    }

    // A restart changes nothing, except the port that only tests leave open.
    machine.stop().await;
    machine.resume().await;
    let second = page(&machine).await;
    assert_eq!(machine.status().await.phones[0].as_str(), "pixel");
    let cookie = cookie.replace(port(&first), port(&second));
    let (status, answer) = http(&second, "GET", "/api/status", &cookie, "").await;
    assert_eq!(status, 200, "{answer}");
    assert!(answer.contains("alpha"));

    let mut client = machine.client().await;
    let pin = Secret("4071".into());
    client.request(&Request::Unlock { pin }).await.unwrap();
    let phone = || "pixel".parse().unwrap();
    let revoke = Request::RevokePhone { phone: phone() };
    client.request(&revoke).await.unwrap();
    assert!(machine.status().await.phones.is_empty());
    let (status, _) = http(&second, "GET", "/api/status", &cookie, "").await;
    assert_eq!(status, 401);
    let off = Request::SetWeb { enabled: false };
    client.request(&off).await.unwrap();
    assert!(machine.status().await.web.is_none());
    assert!(TcpStream::connect(&second).await.is_err());
}

/// Pairing a phone needed the PIN of the first room, and of no other.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_sees_every_room_but_each_keeps_its_own_pin() {
    let machine = Machine::start(&Addresses::default()).await;
    machine.create("alpha").await;
    let another = |password: &str| Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(password.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    let mut office = machine.client().await;
    // There is one password for all rooms, and another one makes none.
    let refused = office.request(&another("staple battery horse")).await;
    assert_eq!(refused.unwrap_err().failure().code, "pair.rejected");
    office.request(&another(PASSWORD)).await.unwrap();
    let room = "office".into();
    office.request(&Request::Select { room }).await.unwrap();
    let new = Some(Secret("4071".into()));
    let pin = Request::SetPin {
        current: None,
        new,
        password: Some(Secret(PASSWORD.into())),
    };
    office.request(&pin).await.unwrap();
    machine
        .ask(Request::SetWeb { enabled: true })
        .await
        .unwrap();
    let Reply::PairCode { url, .. } = machine.ask(Request::PairPhone).await.unwrap() else {
        panic!("no code");
    };
    let host = page(&machine).await;
    let code = url.split_once("#pair=").unwrap().1;
    let body = format!(r#"{{"code":"{code}","name":"pixel"}}"#);
    let (_, answer) = http(&host, "POST", "/api/pair", "", &body).await;
    let cookie = answer
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .and_then(|cookie| cookie.split(';').next())
        .unwrap()
        .to_owned();
    let rooms = machine.status().await.rooms;
    let id = |name: &str| {
        let found = rooms.iter().find(|s| s.name.as_str() == name);
        found.unwrap().id.clone()
    };
    let post = async |room: &str, path: &str, body: &str| {
        let path = format!("/api/{}/{path}", id(room));
        http(&host, "POST", &path, &cookie, body).await
    };
    let auto = r#"{"scope":{"machine":"alpha"},"policy":"auto"}"#;
    // Without a PIN of its own, that room gets stricter and nothing else.
    let block = r#"{"scope":{"machine":"alpha"},"policy":"block"}"#;
    assert_eq!(post("home", "policy", block).await.0, 204);
    let (status, answer) = post("home", "policy", auto).await;
    assert_eq!(status, 409, "{answer}");
    assert!(answer.contains("change.needs_pin"), "{answer}");
    // More often than a wrong PIN would be allowed.
    for _ in 0..8 {
        let (status, answer) = post("office", "policy", auto).await;
        assert_eq!(status, 409, "{answer}");
        assert!(answer.contains("control.locked"), "{answer}");
    }
    let (status, answer) = post("office", "unlock", r#"{"pin":"4071"}"#).await;
    assert_eq!(status, 204, "{answer}");
    let (status, answer) = post("office", "policy", auto).await;
    assert_eq!(status, 204, "{answer}");
    let (_, answer) = http(
        &host,
        "GET",
        &format!("/api/{}/status", id("office")),
        &cookie,
        "",
    )
    .await;
    assert!(answer.contains(r#""unlocked":true"#), "{answer}");
}
