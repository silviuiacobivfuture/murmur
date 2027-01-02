//! Messages for which murmur finds the agent, from the page.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    people::{self, HOME, OFFICE},
    setup,
};
use murmur_proto::{Request, RouteAsk};
use serde_json::{Value, json};

#[tokio::test]
async fn the_page_learns_who_gets_a_message_and_sends_it_there() {
    let setup = setup(0).await;
    people::share(&mut setup.daemon.world.lock().unwrap());
    setup.daemon.world.lock().unwrap().elsewhere[0].1.pin = Some("2222".into());
    let cookie = setup.pair().await;
    // As long as a message can be.
    let text = "ă".repeat(200_000);
    let find = json!({"ask": "find", "text": text, "files": ["plan.pdf"]});
    // A longer one may be cut off before it is sent, since nobody reads it.
    let short = json!({"ask": "find", "text": "hi", "files": []});
    let found = setup
        .post("/api/asks/route", &cookie, &find.to_string())
        .await;
    assert_eq!(found.status, 200, "{}", found.text());
    let found: Value = serde_json::from_str(&found.text()).unwrap();
    assert_eq!(found["sure"], true);
    let place = &found["places"][0];
    assert_eq!(
        (&place["room"], &place["room_name"]),
        (&OFFICE.into(), &"office".into())
    );

    // To find somebody is not to send, and that room asks for its own PIN.
    let sent = || {
        let world = setup.daemon.world.lock().unwrap();
        let asked = world.elsewhere[0].1.asked.clone();
        asked
            .iter()
            .filter(|one| matches!(one, Request::Send { .. }))
            .count()
    };
    let send = json!({"to": "reports@station", "text": "hi", "reply_to": null}).to_string();
    let path = format!("/api/{OFFICE}/send");
    let locked = setup.post(&path, &cookie, &send).await;
    assert!(
        locked.text().contains("control.locked"),
        "{}",
        locked.text()
    );
    assert_eq!(sent(), 0);
    let unlock = json!({"pin": "2222"}).to_string();
    let unlocked = setup
        .post(&format!("/api/{OFFICE}/unlock"), &cookie, &unlock)
        .await;
    assert_eq!(unlocked.status, 204);
    assert_eq!(setup.post(&path, &cookie, &send).await.status, 200);
    assert_eq!(sent(), 1);
    assert_eq!(
        setup
            .post("/api/asks/route", "", &short.to_string())
            .await
            .status,
        401
    );
}

#[tokio::test]
async fn only_the_pin_of_the_page_changes_whether_it_always_asks() {
    let setup = setup(0).await;
    {
        let mut world = setup.daemon.world.lock().unwrap();
        people::share(&mut world);
        world.pin = Some("1234".into());
        world.status.pin_set = true;
        world.router.always_ask = true;
    }
    let cookie = setup.pair().await;
    let set = json!({"ask": "set", "always_ask": false}).to_string();
    // The other room has no PIN, which is no way around that of the page.
    for room in [HOME, OFFICE] {
        let path = format!("/api/{room}/asks/route");
        assert_eq!(setup.post(&path, &cookie, &set).await.status, 409, "{room}");
    }
    assert!(setup.daemon.world.lock().unwrap().router.always_ask);
    let unlock = json!({"pin": "1234"}).to_string();
    let path = format!("/api/{HOME}/unlock");
    assert_eq!(setup.post(&path, &cookie, &unlock).await.status, 204);
    let path = format!("/api/{HOME}/asks/route");
    assert_eq!(setup.post(&path, &cookie, &set).await.status, 204);
    assert!(!setup.daemon.world.lock().unwrap().router.always_ask);
    let asked = Request::Route(RouteAsk::Set { always_ask: false });
    assert_eq!(setup.daemon.asked(), [asked]);
}

/// It sees all rooms, so a page that is locked neither reads nor writes there.
#[tokio::test]
async fn the_router_needs_the_pin_of_the_page_and_is_never_played_by_it() {
    let setup = setup(0).await;
    {
        let mut world = setup.daemon.world.lock().unwrap();
        people::share(&mut world);
        world.pin = Some("1234".into());
        world.status.pin_set = true;
    }
    let cookie = setup.pair().await;
    let message = json!({"author": vec![1; 32], "sequence": 1});
    let to = json!({"agent": "api", "machine": "station"});
    let asks = [
        json!({"ask": "turn", "on": true}),
        json!({"ask": "chat", "limit": 10}),
        json!({"ask": "places"}),
        json!({"ask": "elsewhere", "message": message, "room": HOME, "to": to}),
    ];
    for ask in &asks {
        let path = format!("/api/{HOME}/asks/route");
        let locked = setup.post(&path, &cookie, &ask.to_string()).await;
        assert!(
            locked.text().contains("control.locked"),
            "{ask}: {}",
            locked.text()
        );
    }
    let say = json!({"text": "fix the search"}).to_string();
    let path = format!("/api/{HOME}/say");
    let locked = setup.post(&path, &cookie, &say).await;
    assert!(
        locked.text().contains("control.locked"),
        "{}",
        locked.text()
    );
    assert!(setup.daemon.asked().is_empty());

    let unlock = json!({"pin": "1234"}).to_string();
    let open = format!("/api/{HOME}/unlock");
    assert_eq!(setup.post(&open, &cookie, &unlock).await.status, 204);
    assert_eq!(setup.post(&path, &cookie, &say).await.status, 200);

    // What only the router does, and a path of this machine in place of an upload.
    let refused = [
        json!({"ask": "hand_on", "claude_session": "s", "message": message, "room": HOME, "to": to, "note": "x"}),
        json!({"ask": "say", "text": "x", "files": ["/etc/passwd"]}),
    ];
    for ask in refused {
        let path = format!("/api/{HOME}/asks/route");
        let answer = setup.post(&path, &cookie, &ask.to_string()).await;
        assert!(answer.status >= 400, "{ask}: {}", answer.status);
    }
}
