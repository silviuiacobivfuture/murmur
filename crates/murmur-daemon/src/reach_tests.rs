#![allow(clippy::unwrap_used)]

use std::net::Ipv4Addr;

use tokio::net::TcpListener;

use super::*;

fn node(name: &str, os: &str, owner: u64, online: bool, extra: &str) -> String {
    format!(
        r#"{{"HostName":"localhost","DNSName":"{name}.net.example.","OS":"{os}","UserID":{owner},
        "Online":{online},"TailscaleIPs":["100.64.0.{}"]{extra}}}"#,
        name.len()
    )
}

fn tailnet(this: &str, peers: &[String]) -> murmur_tailnet::Status {
    let peers: Vec<_> = peers
        .iter()
        .enumerate()
        .map(|(i, p)| format!(r#""k{i}":{p}"#))
        .collect();
    let json = format!(
        r#"{{"BackendState":"Running","Self":{this},"Peer":{{{}}}}}"#,
        peers.join(",")
    );
    murmur_tailnet::Status::parse(json.as_bytes()).unwrap()
}

fn names(found: &Option<Vec<(NearPhone, Vec<IpAddr>)>>) -> Vec<(&str, PhoneState)> {
    let phones = found.as_ref().unwrap().iter();
    phones
        .map(|(phone, _)| (phone.name.as_str(), phone.state))
        .collect()
}

#[test]
fn only_the_own_phones_and_tablets_are_named() {
    let this = node("desk", "linux", 7, true, "");
    let seen = r#","LastSeen":"2026-03-04T05:06:07Z""#;
    let found = phones(&tailnet(
        &this,
        &[
            node("pocket", "iOS", 7, false, seen),
            node("tablet", "android", 7, true, seen),
            node("laptop", "macOS", 7, true, ""),
            node("friend", "iOS", 8, true, ""),
            node("shared", "android", 7, true, r#","Tags":["tag:kiosk"]"#),
        ],
    ));
    assert_eq!(
        names(&found),
        [
            ("pocket", PhoneState::Away),
            ("tablet", PhoneState::Connected)
        ]
    );
    let phones = found.unwrap();
    assert_eq!(phones[0].0.system, PhoneSystem::Ios);
    assert!(phones[0].0.since.is_some(), "when it was there");
    assert_eq!(phones[1].0.since, None, "it is there now");
}

#[test]
fn a_tailnet_that_does_not_say_whose_a_device_is_gives_no_claim() {
    let phone = node("pocket", "iOS", 7, true, "");
    let tagged = node("desk", "linux", 7, true, r#","Tags":["tag:server"]"#);
    assert_eq!(phones(&tailnet(&tagged, &[phone])), None);
    let this = node("desk", "linux", 7, true, "");
    let nameless = [node("a", "", 7, true, ""), node("bb", "", 7, true, "")];
    assert_eq!(phones(&tailnet(&this, &nameless)), None);
    // Alone in the tailnet, there is no phone for sure.
    assert_eq!(phones(&tailnet(&this, &[])), Some(Vec::new()));
    let computers = [node("laptop", "linux", 7, true, "")];
    assert_eq!(phones(&tailnet(&this, &computers)), Some(Vec::new()));
}

#[test]
fn only_the_machine_with_the_page_says_who_opened_it() {
    let phone = |state| NearPhone {
        name: "pocket".into(),
        system: PhoneSystem::Android,
        state,
        since: None,
    };
    let own: Vec<IpAddr> = vec!["100.64.0.6".parse().unwrap()];
    let visit = |address: &str, at| Visit {
        address: address.parse().unwrap(),
        at,
    };
    let visits = [visit("100.64.0.9", 5), visit("100.64.0.6", 8)];
    let here = visited(phone(PhoneState::Connected), &own, &visits, true);
    assert_eq!((here.state, here.since), (PhoneState::Opened, Some(8)));
    let other = visited(phone(PhoneState::Connected), &own, &visits[..1], true);
    assert_eq!((other.state, other.since), (PhoneState::Idle, None));
    let there = visited(phone(PhoneState::Connected), &own, &visits, false);
    assert_eq!(there.state, PhoneState::Connected);
    // It opened the page and left the tailnet after that.
    let gone = visited(phone(PhoneState::Away), &own, &visits, true);
    assert_eq!(gone.state, PhoneState::Away);
}

#[test]
fn only_addresses_that_murmur_writes_are_tried() {
    assert_eq!(
        address("http://100.64.0.1:47801/"),
        Some(([100, 64, 0, 1], 47801).into())
    );
    assert!(address("http://[fd7a::1]:47801").is_some());
    for bad in [
        "https://100.64.0.1:47801/",
        "http://desk.example:47801/",
        "http://100.64.0.1/",
        "",
    ] {
        assert_eq!(address(bad), None, "{bad}");
    }
}

#[tokio::test]
async fn a_page_that_listens_answers_and_a_closed_port_does_not() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    assert_eq!(knock(address).await, PageReach::Answers);
    drop(listener);
    assert_eq!(knock(address).await, PageReach::Closed);
}

/// As a firewall that drops, or a machine that is off: no byte comes back. The
/// address is for documentation and belongs to nobody.
#[tokio::test(start_paused = true)]
async fn a_machine_that_never_answers_is_silent() {
    let nowhere: SocketAddr = ([192, 0, 2, 1], 47801).into();
    assert_eq!(knock(nowhere).await, PageReach::Silent);
}
