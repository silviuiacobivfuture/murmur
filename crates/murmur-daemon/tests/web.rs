//! The mobile page of a real daemon, used over HTTP as a phone would.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Addresses, Machine};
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
async fn a_paired_phone_controls_the_session_until_revoked() {
    let mut machine = Machine::start(&Addresses::default()).await;
    let turn_on = || Request::SetWeb { enabled: true };
    assert_eq!(machine.code(turn_on()).await, "session.none");
    machine.create("alpha").await;
    machine.enable("sa", "One").await;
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

    // The PIN stops local programs, but not a phone that the user paired.
    let pin = Request::SetPin {
        current: None,
        new: Some(Secret("4071".into())),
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
    let (status, answer) = http(&first, "POST", "/api/policy", &cookie, change).await;
    assert_eq!(status, 204, "{answer}");
    let policy = machine.status().await.machines[0].agents[0].policy;
    assert_eq!(
        (policy.policy, policy.source),
        (Policy::Auto, PolicySource::Agent)
    );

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
