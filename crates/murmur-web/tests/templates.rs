//! A template from a file, as the page sends it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    Setup,
    http::Answer,
    people::{self, HOME},
    setup,
};
use murmur_proto::{Request, RoomAsk};
use serde_json::{Value, json};

async fn shared() -> (Setup, String) {
    let setup = setup(0).await;
    people::share(&mut setup.daemon.world.lock().unwrap());
    let cookie = setup.pair().await;
    (setup, cookie)
}

impl Setup {
    async fn ask(&self, cookie: &str, room: &str, path: &str, body: &Value) -> Answer {
        let path = format!("/api/{room}/{path}");
        self.post(&path, cookie, &body.to_string()).await
    }

    fn asked(&self) -> Vec<Request> {
        self.daemon.world.lock().unwrap().asked.clone()
    }
}

/// The checks are those of the terminal, and to read it keeps nothing.
#[tokio::test]
async fn a_template_from_a_file_is_read_and_shown_before_it_is_kept() {
    let (setup, cookie) = shared().await;
    let good = json!({"murmur_template": 1, "name": "docs", "rules": "Short words.\nNo jokes."});
    let bytes = |text: &str| json!({ "bytes": text.as_bytes() });
    let answer = setup
        .ask(&cookie, HOME, "template", &bytes(&good.to_string()))
        .await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let found: Value = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!(
        found["parts"],
        json!([["Rules", ["Short words.", "No jokes."]]])
    );
    assert_eq!(setup.asked(), []);

    for (file, why) in [
        ("PK\u{3}", "no JSON"),
        (r#"{"name":"docs"}"#, "is not 1"),
        (
            r#"{"murmur_template":1,"name":"docs","key":"x"}"#,
            "unknown field",
        ),
        (
            "{\"murmur_template\":1,\"name\":\"docs\",\"rules\":\"a\u{202e}b\"}",
            "nobody can see",
        ),
        (&"x".repeat(17 * 1024), "larger than 16 KB"),
    ] {
        let answer = setup.ask(&cookie, HOME, "template", &bytes(file)).await;
        assert!(answer.status >= 400, "{file}");
        let text = answer.text();
        assert!(
            text.contains("template.invalid") && text.contains(why),
            "{text}"
        );
    }
    let save =
        json!({"ask": "save_template", "from": {"file": found["template"]}, "replace": false});
    let answer = setup.ask(&cookie, HOME, "asks/room", &save).await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    assert!(matches!(
        &setup.asked()[..],
        [Request::Room(RoomAsk::SaveTemplate { replace: false, .. })]
    ));
}
