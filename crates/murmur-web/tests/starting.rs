//! Starting agents and writing to subagents from the page.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Setup, http::Answer, setup, starts};
use murmur_proto::{Request, Sender, StartAsk, SubagentAsk};
use serde_json::{Value, json};

impl Setup {
    async fn ask(&self, cookie: &str, group: &str, body: &Value) -> Answer {
        let path = format!("/api/asks/{group}");
        self.post(&path, cookie, &body.to_string()).await
    }
}

fn read(answer: &Answer) -> Value {
    assert_eq!(answer.status, 200, "{}", answer.text());
    serde_json::from_slice(&answer.body).unwrap()
}

#[tokio::test]
async fn the_page_looks_and_starts() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let look = json!({"ask": "look", "machine": "station"});
    let place = read(&setup.ask(&cookie, "start", &look).await);
    assert_eq!(place["start"], "place");
    assert_eq!(place["allowed"], true);
    let new = json!({"ask": "new", "machine": "station", "agent": {
        "folder": "/home/dev/projects/shop", "name": "shop", "roles": ["worker"], "window": true,
    }});
    let begun = read(&setup.ask(&cookie, "start", &new).await);
    assert_eq!(
        begun,
        json!({"reply": "start", "start": "begun", "id": "s1"})
    );
    let status = setup.get("/api/status", &cookie).await.text().to_owned();
    assert!(status.contains(r#""step":"asked""#), "{status}");
}

/// The page speaks for the Human, whatever it says.
#[tokio::test]
async fn a_wish_comes_from_the_human() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let wish = json!({
        "ask": "wish", "machine": "studio", "from": {"agent": "docs"}, "name": null, "why": "x",
    });
    read(&setup.ask(&cookie, "start", &wish).await);
    let asked = setup.daemon.asked();
    let [Request::Start(StartAsk::Wish { from, .. })] = &asked[..] else {
        panic!("{asked:?}")
    };
    assert_eq!(*from, Sender::User);
}

#[tokio::test]
async fn the_yes_for_a_machine_needs_the_pin_and_perhaps_the_password() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let mut permit = json!({
        "ask": "permit", "machine": "laptop", "allowed": true, "parts": ["starts"], "folders": null,
    });
    setup.daemon.world.lock().unwrap().pin = Some(starts::PIN.into());
    let refused = setup.ask(&cookie, "control", &permit).await;
    assert!(refused.text().contains("control.locked"));
    {
        let mut world = setup.daemon.world.lock().unwrap();
        world.pin = None;
        world.starting.password = true;
    }
    let refused = setup.ask(&cookie, "control", &permit).await;
    assert!(refused.text().contains("proof.password"));
    permit["password"] = "secret-of-the-room".into();
    let done = setup.ask(&cookie, "control", &permit).await;
    assert_eq!(read(&done)["result"], "permitted");
    assert!(!done.text().contains("secret-of-the-room"));
}

#[tokio::test]
async fn the_human_writes_to_a_subagent_only_with_the_pin() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let tell = json!({
        "ask": "tell", "agent": {"agent": "api-review", "machine": "station"}, "subagent": "a1",
        "text": "Look at the app too",
    });
    let sent = read(&setup.ask(&cookie, "subagents", &tell).await);
    assert_eq!(sent[0]["state"], "ready");
    let asked = setup.daemon.asked();
    assert!(matches!(
        &asked[..],
        [Request::Subagents(SubagentAsk::Tell { through: false, .. })]
    ));
    setup.daemon.world.lock().unwrap().pin = Some(starts::PIN.into());
    let refused = setup.ask(&cookie, "subagents", &tell).await;
    assert!(refused.text().contains("control.locked"));
}

/// These are for hooks and for programs that murmur started, which know their ID.
#[tokio::test]
async fn what_belongs_to_programs_is_not_offered() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let hook = json!({"claude_session": "c", "id": "a1", "kind": "Explore"});
    let stop = json!({
        "ask": "stop", "claude_session": "c", "id": "a1", "kind": "x", "said": "", "ends": true,
    });
    let mut take = hook.clone();
    take["ask"] = "take".into();
    for (group, body) in [
        ("start", json!({"ask": "desktop", "terminal": null})),
        (
            "start",
            json!({"ask": "opened", "id": "s1", "failure": null}),
        ),
        ("start", json!({"ask": "take", "id": "s1"})),
        ("start", json!({"ask": "ran", "id": "s1", "failure": null})),
        ("subagents", take),
        ("drive", json!({"ask": "listen", "claude_session": "c"})),
        (
            "drive",
            json!({"ask": "tell", "claude_session": "c", "dropped": true}),
        ),
        (
            "drive",
            json!({"ask": "ran", "claude_session": "c", "id": "r1", "how": "works"}),
        ),
        ("subagents", stop),
    ] {
        let answer = setup.ask(&cookie, group, &body).await;
        assert_eq!(answer.status, 404, "{body}");
        assert!(answer.text().contains("web.not_offered"));
    }
    assert!(setup.daemon.asked().is_empty());
}
