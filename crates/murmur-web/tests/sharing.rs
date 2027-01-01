//! A room shared with another person, as far as the page asks for it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{nets, setup, share};
use murmur_proto::{LoginAsk, Request, ShareAsk};
use serde_json::{Value, json};

const PATH: &str = "/api/asks/share";

#[tokio::test]
async fn access_is_given_only_with_the_password_and_each_time() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    assert!(share::play(
        "share owner",
        &mut setup.daemon.world.lock().unwrap()
    ));
    let mut give = json!({
        "ask": "give", "with": "bo", "level": "full", "machines": ["desk"],
        "millis": 3_600_000, "trusted": ["remove_agent"],
    });
    let answer = setup.post(PATH, &cookie, &give.to_string()).await;
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("login.password"));

    give["password"] = json!("a guess");
    let answer = setup.post(PATH, &cookie, &give.to_string()).await;
    assert!(answer.text().contains("pair.rejected"));
    assert!(setup.daemon.world.lock().unwrap().shares.given.is_empty());

    give["password"] = json!(nets::PASSWORD);
    let answer = setup.post(PATH, &cookie, &give.to_string()).await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    // The password goes on its own way and is not in what the daemon writes down.
    let asked = setup.daemon.asked();
    let [.., login, given] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert!(matches!(
        login,
        Request::Login(LoginAsk::In { once: true, .. })
    ));
    assert!(matches!(given, Request::Share(ShareAsk::Give { .. })));

    let shown = setup.post(PATH, &cookie, r#"{"ask":"show"}"#).await;
    let shown: Value = serde_json::from_str(&shown.text()).unwrap();
    assert_eq!(shown["state"]["given"][0]["human"], "bo");

    // The one before does not count for a second time.
    give.as_object_mut().unwrap().remove("password");
    let answer = setup.post(PATH, &cookie, &give.to_string()).await;
    assert!(answer.text().contains("login.password"));

    let answer = setup
        .post(PATH, &cookie, r#"{"ask":"end","with":"bo"}"#)
        .await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    assert!(setup.daemon.world.lock().unwrap().shares.given.is_empty());
}

#[tokio::test]
async fn what_a_guest_did_is_shown_also_after_the_end() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    share::play("share owner full", &mut setup.daemon.world.lock().unwrap());
    for ask in [
        r#"{"ask":"end","with":"bo"}"#,
        r#"{"ask":"done","by":"bo"}"#,
    ] {
        let answer = setup.post(PATH, &cookie, ask).await;
        if answer.status == 204 {
            continue;
        }
        let shown: Value = serde_json::from_str(&answer.text()).unwrap();
        let text = &shown["done"][0]["act"]["write"]["text"];
        assert_eq!(text, "Use the list for Switzerland.");
        assert!(shown["done"][4]["act"].is_null());
    }
    let none = setup
        .post(PATH, &cookie, r#"{"ask":"done","by":"ann"}"#)
        .await;
    assert!(none.text().contains(r#""done":[]"#), "{}", none.text());
}

#[tokio::test]
async fn a_guest_asks_through_the_page_and_gets_every_answer() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    share::play(
        "share guest answer",
        &mut setup.daemon.world.lock().unwrap(),
    );
    let ask = |guest: Value| json!({"ask": "guest", "machine": "desk", "guest": guest}).to_string();
    let id = json!({"author": vec![1; 32], "sequence": 810});
    let decide = ask(json!({"act": {"decide": {"message": id, "allow": true}}}));
    let write = ask(json!({"act": {"write": {"agent": "api", "text": "hi"}}}));
    let look = ask(json!({"look": {"before": null}}));
    for (body, expected) in [
        (&decide, r#""answer":"done""#),
        (&write, r#""refused":{"level":"full"}"#),
        (&look, r#""view":{"#),
    ] {
        let answer = setup.post(PATH, &cookie, body).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(answer.text().contains(expected), "{}", answer.text());
    }

    // With a PIN it is asked for, as for all that is done here.
    {
        let mut world = setup.daemon.world.lock().unwrap();
        world.pin = Some("1234".into());
        world.status.pin_set = true;
    }
    let answer = setup.post(PATH, &cookie, &decide).await;
    assert!(answer.text().contains("control.locked"));
    let end = setup
        .post(PATH, &cookie, r#"{"ask":"end","with":"ann"}"#)
        .await;
    assert_eq!(end.status, 204, "ending is always possible");
}
