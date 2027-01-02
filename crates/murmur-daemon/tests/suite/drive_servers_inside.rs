//! A daemon that somebody started from inside a Claude, and one that runs as usual.

use super::drive_servers::{Shop, change, put, remove};
use crate::common::{PASSWORD, pair};

/// Claude Code decides that, and murmur does not hide from it where it was started.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_from_inside_a_claude_saves_no_server_and_loses_none() {
    let (mut a, _b) = pair().await;
    let around = vec![("CLAUDECODE", "1".into())];
    let shop = Shop::open_around(&mut a, "s1", around).await;
    for wish in [put("db", true), put("new", false)] {
        for yes in [None, Some(Some(PASSWORD))] {
            let refused = a.ask(change("one@alpha", wish.clone(), yes)).await;
            let refused = refused.unwrap_err().failure();
            assert_eq!(refused.code, "parts.inside");
            assert!(refused.fix.contains("murmur service restart"));
        }
    }
    assert!(shop.claude.calls("mcp").is_empty());
    // To take one out is not refused there, and it sees the same environment.
    a.ask(change("one@alpha", remove("db"), Some(None)))
        .await
        .unwrap();
    assert_eq!(shop.claude.read("around").trim(), "1");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_from_outside_saves_a_server() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    let yes = change("one@alpha", put("new", false), Some(Some(PASSWORD)));
    a.ask(yes).await.unwrap();
    assert_eq!(shop.claude.calls("mcp"), ["mcp add-json new - -s user"]);
    assert_eq!(shop.claude.read("around").trim(), "");
}
