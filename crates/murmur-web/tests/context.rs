//! The texts that tell agents how to work, as the page asks for them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::setup;
use murmur_proto::{ContextAsk, ContextOf, Request, Sender};
use serde_json::json;

#[tokio::test]
async fn the_page_writes_in_the_name_of_the_human_only() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    // As long as a text can be, and as an agent, which the page never is.
    let text = "ă".repeat(4_000);
    let agent = json!({"agent": "api"});
    for body in [
        json!({"ask": "set", "from": agent, "of": "global", "text": text, "over": "aa-9"}),
        json!({"ask": "propose", "from": agent, "of": {"agent": {"agent": "api", "machine": "desk"}}, "way": "add",
            "text": text, "why": "x"}),
    ] {
        let body = body.to_string();
        let answer = setup.post("/api/asks/context", &cookie, &body);
        assert!(matches!(answer.await.status, 200 | 204));
        match setup.daemon.asked().last() {
            Some(Request::Context(
                ContextAsk::Set {
                    from, text: sent, ..
                }
                | ContextAsk::Propose {
                    from, text: sent, ..
                },
            )) => assert_eq!((from, sent), (&Sender::User, &text)),
            other => panic!("{other:?}"),
        }
    }
    let body = json!({"ask": "show", "of": "room"}).to_string();
    assert_eq!(setup.post("/api/asks/context", "", &body).await.status, 401);
    setup.post("/api/asks/context", &cookie, &body).await;
    let of = ContextOf::Room;
    let show = Request::Context(ContextAsk::Show { of });
    assert_eq!(setup.daemon.asked().last(), Some(&show));
}

/// Ten earlier turns with full texts are more than other requests may have.
#[tokio::test]
async fn a_long_conversation_with_claude_fits() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let long = "ă".repeat(4_000);
    let turn = json!({"wish": "shorter", "text": long});
    let body = json!({"ask": "help", "id": "h", "of": "global", "text": long, "wish": "shorter",
        "turns": vec![turn; 10], "facts": true});
    let body = body.to_string();
    let answer = setup.post("/api/asks/context", &cookie, &body);
    assert!(matches!(answer.await.status, 200 | 204));
}
