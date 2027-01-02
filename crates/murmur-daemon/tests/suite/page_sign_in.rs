//! Signing in on the page with the password of murmur, and the list of devices.

use std::time::Duration;

use murmur_proto::{PageAsk, Request, SignIn, Status};

use crate::common::{pages::*, phone::Browser, *};

const PIXEL: &str = "pixel";

fn names(status: &Status) -> Vec<&str> {
    status.phones.iter().map(|name| name.as_str()).collect()
}

fn new(status: &Status) -> Vec<SignIn> {
    let page = status.roles.page.clone();
    page.map(|page| page.new).unwrap_or_default()
}

/// All machines hear of it, and one answer counts for all.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_sign_in_is_told_everywhere_until_the_human_knows_it() {
    let [a, mut b] = with_page().await;
    let phone = Browser::pair(&a, PIXEL).await;
    assert_eq!((phone.status().await, phone.name.as_str()), (200, PIXEL));
    for machine in [&a, &b] {
        let status = machine.until("it is told", |s| !new(s).is_empty()).await;
        let [one] = &new(&status)[..] else {
            panic!("one new device");
        };
        assert_eq!((one.name.as_str(), one.machine.as_str()), (PIXEL, "alpha"));
        assert!(one.from.is_loopback());
    }
    let device = new(&b.status().await)[0].device;
    b.ask(Request::Page(PageAsk::Known { device }))
        .await
        .unwrap();
    for machine in [&a, &b] {
        machine.until("it is known", |s| new(s).is_empty()).await;
    }
    // Also after a restart.
    b.stop().await;
    b.resume().await;
    b.until("both online", all_online(2)).await;
    assert!(new(&b.status().await).is_empty());
    assert_eq!(phone.status().await, 200);
}

/// "That was not me", from the other machine.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_was_ended_is_out_at_once_and_everywhere() {
    let [a, b] = with_page().await;
    let phone = Browser::pair(&a, PIXEL).await;
    let pass = phone.until_pass_for("beta").await;
    b.until("it is known", |s| names(s) == [PIXEL]).await;
    let revoke = Request::RevokePhone {
        phone: PIXEL.parse().unwrap(),
    };
    b.ask(revoke).await.unwrap();
    until_out(&phone).await;
    for machine in [&a, &b] {
        machine.until("no device", |s| names(s).is_empty()).await;
        assert!(new(&machine.status().await).is_empty());
    }
    move_to(&a, Some("beta")).await;
    until_served(&[&a, &b], "beta").await;
    assert_eq!(Browser::enter(&pass).await.unwrap_err(), "web.bad_pass");
    // The password opens the page again, for a device with another ID.
    let again = Browser::pair(&b, PIXEL).await;
    assert_eq!(again.status().await, 200);
}

async fn until_out(phone: &Browser) {
    let out = async {
        while phone.status().await != 401 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, out).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn all_others_can_be_ended_at_once() {
    let [a, b] = with_page().await;
    let (one, two) = (
        Browser::pair(&a, PIXEL).await,
        Browser::pair(&a, PIXEL).await,
    );
    assert_eq!(two.name, "pixel-2");
    b.until("both are known", |s| s.phones.len() == 2).await;
    let (code, answer) = one.post("/api/web", r#"{"ask":"end_all"}"#).await;
    assert_eq!(code, 204, "{answer}");
    until_out(&two).await;
    assert_eq!(one.status().await, 200, "the one that asked stays");
    b.until("one is left", |s| names(s) == [PIXEL]).await;

    b.ask(Request::Page(PageAsk::EndAll { keep: None }))
        .await
        .unwrap();
    until_out(&one).await;
    a.until("none is left", |s| s.phones.is_empty()).await;
}

/// A device that is signed in may move the page, as the window does.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_moves_itself_to_another_machine() {
    let [a, b] = with_page().await;
    let phone = Browser::pair(&a, PIXEL).await;
    let (code, answer) = phone
        .post("/api/web", r#"{"ask":"move","to":"beta"}"#)
        .await;
    assert_eq!(code, 204, "{answer}");
    until_served(&[&a, &b], "beta").await;
}

/// Devices that signed in on the two sides of a split are both known afterwards, and one
/// that was ended on one side is out on both.
#[tokio::test(flavor = "multi_thread")]
async fn each_side_of_a_split_knows_the_devices_of_the_other_one_later() {
    let [mut a, mut b] = with_page().await;
    Browser::pair(&a, "old").await;
    b.until("it is known", |s| names(s) == ["old"]).await;
    for machine in [&mut a, &mut b] {
        machine.stop().await;
        raw::forget_addresses(machine);
    }
    let (here, there) = (Addresses::default(), Addresses::default());
    a.addresses = here.clone();
    b.addresses = there.clone();
    a.resume().await;
    b.resume().await;
    Browser::pair(&a, "one").await;
    Browser::pair(&b, "two").await;
    let phone = "old".parse().unwrap();
    b.ask(Request::RevokePhone { phone }).await.unwrap();
    let found = there.lock().unwrap().clone();
    here.lock().unwrap().extend(found);
    for machine in [&a, &b] {
        let both = |s: &Status| {
            let mut names = names(s);
            names.sort_unstable();
            names == ["one", "two"]
        };
        machine.until("the same devices", both).await;
    }
}
