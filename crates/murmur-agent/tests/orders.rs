//! The hooks that bring the orders of the Human into a Claude, and take back their results.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::Fake;
use murmur_agent::listen_for_orders;
use murmur_client::{Lines, Listener};
use murmur_proto::{DriveAsk, DriveOrder, DriveReply, Reply, Request, Tunes};
use serde_json::{Value, json};

const BEGIN: &str = r#"{"session_id":"s1","own":{"model":"opus"},"commands":[{"name":"compact","description":"d","source":"builtin"}],"subagents":{}}"#;

/// What the plugin gets if the daemon says this and then goes.
async fn heard(replies: Vec<DriveReply>) -> (Option<Request>, u8, Vec<Value>) {
    let fake = Fake::stopped();
    let mut listener = Listener::bind(&fake.context.socket).await.unwrap();
    let daemon = tokio::spawn(async move {
        let mut lines = Lines::new(listener.accept().await.unwrap());
        let asked = lines.read::<Request>().await.unwrap();
        for reply in replies {
            lines.write(&Reply::Drive(reply)).await.unwrap();
        }
        asked
    });
    let mut out = Vec::new();
    let ended = listen_for_orders(BEGIN.as_bytes(), &fake.context, &mut out).await;
    let lines = String::from_utf8(out).unwrap();
    let lines = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap());
    (daemon.await.unwrap(), ended.code, lines.collect())
}

#[tokio::test]
async fn each_order_is_one_line() {
    let run = DriveOrder::Run {
        id: "r1".into(),
        command: "compact".into(),
        words: "two\nlines".into(),
    };
    let orders = vec![
        DriveReply::Order(DriveOrder::Tune(Tunes::default())),
        DriveReply::Order(run),
    ];
    let (asked, code, lines) = heard(orders).await;
    let Some(Request::Drive(DriveAsk::Listen {
        claude_session,
        told,
    })) = asked
    else {
        panic!("unexpected {asked:?}");
    };
    assert_eq!(claude_session, "s1");
    assert_eq!(told.commands.unwrap()[0].name, "compact");
    assert_eq!(lines[0]["order"], "tune");
    let wanted = json!({"order": "run", "id": "r1", "command": "compact", "words": "two\nlines"});
    assert_eq!(lines[1], wanted);
    // The daemon went, so the plugin tries again.
    assert_eq!(code, 1);
}

#[tokio::test]
async fn a_claude_that_is_no_agent_hears_nothing_and_stops() {
    let (_, code, lines) = heard(vec![DriveReply::Nobody]).await;
    assert_eq!((code, lines.len()), (0, 0));
    // Nor does anything happen where murmur does not run.
    let fake = Fake::stopped();
    let mut out = Vec::new();
    let ended = listen_for_orders(BEGIN.as_bytes(), &fake.context, &mut out).await;
    assert_eq!((ended.code, out.len()), (0, 0));
}
