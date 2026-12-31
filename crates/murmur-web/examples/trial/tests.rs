#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{net::IpAddr, sync::Arc, time::Duration};

use aws_lc_rs::{
    aead::Aad,
    agreement::{ECDH_P256, PrivateKey},
    signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as BASE64},
};
use rustls::{
    RootCertStore,
    client::{WebPkiServerVerifier, danger::ServerCertVerifier},
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use ureq::tls::{Certificate, RootCerts};

use crate::{
    certificates::{Signed, Trial},
    push::{Keys, Subscription, encrypt_with, is_push_service, public_key, secrets},
    record::Record,
    send,
};

const HERE: &str = "127.0.0.1";

fn bytes(text: &str) -> Vec<u8> {
    BASE64.decode(text).unwrap()
}

/// Section 5 of RFC 8291.
#[test]
fn it_encrypts_as_the_standard_does() {
    let keys = Keys {
        p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(),
        auth: "BTBZMqHH6r4Tts7J_aSIgg".into(),
    };
    let own = bytes("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw");
    let own = PrivateKey::from_private_key(&ECDH_P256, &own).unwrap();
    let salt = bytes("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
    let text = b"When I grow up, I want to be a watermelon";
    let sealed = encrypt_with(&keys, text, &own, salt).unwrap();
    let expected = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";
    assert_eq!(BASE64.encode(sealed), expected);
}

#[test]
fn only_push_services_are_called() {
    for good in [
        "https://web.push.apple.com/QGk",
        "https://fcm.googleapis.com/fcm/send/a",
        "https://updates.push.services.mozilla.com:443/wpush/v2/a",
        "https://wns2-par02p.notify.windows.com/w/?token=a",
    ] {
        assert!(is_push_service(good), "{good}");
    }
    for bad in [
        "http://web.push.apple.com/a",
        "https://web.push.apple.com:8443/a",
        "https://web.push.apple.com.example.com/a",
        "https://push.apple.com@127.0.0.1/a",
        "https://127.0.0.1/a",
        "https://notify.windows.com.example/a",
        "/a",
        "",
    ] {
        assert!(!is_push_service(bad), "{bad}");
    }
}

fn check(trial: &Trial, signed: &Signed, host: &str) -> Result<(), rustls::Error> {
    let mut roots = RootCertStore::empty();
    roots.add(trial.ca().unwrap().into()).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = WebPkiServerVerifier::builder_with_provider(roots.into(), provider);
    let certificate = CertificateDer::from(STANDARD.decode(&signed.certificate).unwrap());
    let host = ServerName::try_from(host.to_owned()).unwrap();
    let verifier = verifier.build().unwrap();
    let checked = verifier.verify_server_cert(&certificate, &[], &host, &[], UnixTime::now());
    checked.map(|_| ())
}

#[test]
fn the_authority_counts_only_for_its_address() {
    for address in ["100.64.0.1", "fd7a:115c:a1e0::1"] {
        let trial = Trial::new(address.parse().unwrap(), None).unwrap();
        check(&trial, &trial.inside, address).unwrap();
        check(&trial, &trial.outside, address).unwrap_err();
        check(&trial, &trial.inside, "100.64.0.2").unwrap_err();
    }
    let trial = Trial::new("100.64.0.1".parse().unwrap(), Some("Desk.example.")).unwrap();
    check(&trial, &trial.inside, "desk.example").unwrap();
    check(&trial, &trial.inside, "other.example").unwrap_err();
}

#[test]
fn a_restart_goes_on_with_the_same_keys_and_never_has_that_of_the_authority() {
    let folder = tempfile::tempdir().unwrap();
    let address: IpAddr = HERE.parse().unwrap();
    let first = Record::create(folder.path(), address, None).unwrap();
    let again = Record::create(folder.path(), address, None).unwrap();
    assert_eq!(first.trial.ca, again.trial.ca);
    assert_eq!(first.trial.push_key, again.trial.push_key);
    let other = Record::create(folder.path(), "127.0.0.2".parse().unwrap(), None);
    assert!(other.is_err());
    let kept = std::fs::read(folder.path().join("trial.json")).unwrap();
    let kept: Value = serde_json::from_slice(&kept).unwrap();
    let mut names: Vec<_> = kept.as_object().unwrap().keys().collect();
    names.sort();
    assert_eq!(
        names,
        ["address", "ca", "inside", "name", "outside", "push_key"]
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = std::fs::metadata(folder.path().join("trial.json")).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
    }
}

/// Reads what a phone would get, as a push service and that phone would.
#[tokio::test]
async fn a_push_service_accepts_it_and_the_phone_reads_it() {
    let folder = tempfile::tempdir().unwrap();
    let record = Arc::new(Record::create(folder.path(), HERE.parse().unwrap(), None).unwrap());
    let phone = PrivateKey::generate(&ECDH_P256).unwrap();
    let public = phone.compute_public_key().unwrap();
    let auth = [7; 16];

    let listener = TcpListener::bind((HERE, 0)).await.unwrap();
    let origin = format!("https://{}", listener.local_addr().unwrap());
    let acceptor = crate::site::acceptor(&record.trial.inside).unwrap();
    let service = tokio::spawn(async move {
        let mut requests = Vec::new();
        for answer in ["201 Created", "307 Temporary Redirect\r\nLocation: /b"] {
            let stream = listener.accept().await.unwrap().0;
            let mut stream = acceptor.accept(stream).await.unwrap();
            let (mut all, mut part) = (Vec::new(), [0; 4096]);
            let request = loop {
                let read = stream.read(&mut part).await.unwrap();
                all.extend(&part[..read]);
                let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") else {
                    continue;
                };
                let head = String::from_utf8_lossy(&all[..end]).to_lowercase();
                let length = head.split("content-length: ").nth(1).unwrap();
                let length: usize = length.lines().next().unwrap().parse().unwrap();
                if all.len() == end + 4 + length {
                    let head = String::from_utf8(all[..end].to_vec()).unwrap();
                    break (head, all[end + 4..].to_vec());
                }
            };
            requests.push(request);
            let answer =
                format!("HTTP/1.1 {answer}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            stream.write_all(answer.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        }
        requests
    });

    let to = Subscription {
        endpoint: format!("{origin}/a"),
        keys: Keys {
            p256dh: BASE64.encode(public.as_ref()),
            auth: BASE64.encode(auth),
        },
    };
    let sender = record.clone();
    let sent = tokio::task::spawn_blocking(move || {
        let root = Certificate::from_der(&sender.trial.ca().unwrap()).to_owned();
        let agent = send::agent(RootCerts::from(vec![root]));
        let first = send::to_one(&agent, &sender, &to).unwrap();
        // It follows nobody to another place.
        let second = send::to_one(&agent, &sender, &to).unwrap_err();
        assert!(second.to_string().contains("307"), "{second}");
        first
    });
    let sent = tokio::time::timeout(Duration::from_secs(30), sent);
    let (id, status) = sent.await.unwrap().unwrap();
    assert_eq!(status, 201);
    let (head, body) = service.await.unwrap().swap_remove(0);

    let header = |name: &str| {
        let mut lines = head.lines().filter_map(|line| line.split_once(": "));
        let found = lines.find(|(key, _)| key.eq_ignore_ascii_case(name));
        found.unwrap_or_else(|| panic!("{name} in {head}")).1
    };
    assert_eq!(header("content-encoding"), "aes128gcm");
    assert_eq!(header("ttl"), "3600");

    // Signed by the key that the browser was given, and for this service only.
    let (token, key) = header("authorization").split_once(", k=").unwrap();
    let own = public_key(&STANDARD.decode(&record.trial.push_key).unwrap()).unwrap();
    assert_eq!(key, own);
    let (signed, signature) = token
        .strip_prefix("vapid t=")
        .unwrap()
        .rsplit_once('.')
        .unwrap();
    let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, bytes(key));
    key.verify(signed.as_bytes(), &bytes(signature)).unwrap();
    let claims: Value = serde_json::from_slice(&bytes(signed.split_once('.').unwrap().1)).unwrap();
    assert_eq!(claims["aud"], origin);

    let (salt, rest) = body.split_at(16);
    let (theirs, sealed) = rest[5..].split_at(65);
    let publics = [public.as_ref(), theirs];
    let (key, nonce) = secrets(&phone, theirs, publics, &auth, salt).unwrap();
    let mut sealed = sealed.to_vec();
    let text = key.open_in_place(nonce, Aad::empty(), &mut sealed).unwrap();
    let (mark, text) = text.split_last().unwrap();
    assert_eq!(*mark, 2);
    let text: Value = serde_json::from_slice(text).unwrap();
    assert_eq!(text["body"], "murmur trial: it works");
    assert_eq!(text["id"], id);
}
