//! What a new lead has to know is given to it until it says that it has it, and
//! to nobody else.

use murmur_daemon::Timing;
use murmur_proto::Request;

use crate::common::claude::{NEW, fetch, follows, leads, may_follow, offline, quick, report, turn};

#[tokio::test(flavor = "multi_thread")]
async fn a_summary_comes_again_until_it_is_confirmed() {
    let (a, mut b, claude) = may_follow(follows()).await;
    a.ask(offline("sa")).await.unwrap();
    let key = claude.key().await;
    claude.is_running(true);
    let (text, hook) = fetch(&b, NEW, &key).await;
    assert!(text.contains("one@alpha"), "{text}");
    drop(hook);
    // As hooks before 0.4.0: they ask for more on the same connection, and show
    // the summary only after that.
    let (again, mut old) = fetch(&b, NEW, &key).await;
    assert_eq!(again, text);
    old.request(&Request::Status).await.unwrap();
    old.received().await;
    old.request(&Request::Status).await.unwrap();

    b.stop().await;
    b.resume().await;
    // Claude Code may start it anew without its key.
    assert_eq!(fetch(&b, NEW, "").await.0, text);
    for other in ["another-session", "sa"] {
        assert_eq!(fetch(&b, other, &key).await.0, "", "{other}");
    }
    assert_eq!(report(&b, NEW, "").await, text);
    for key in [key.as_str(), ""] {
        assert_eq!(report(&b, NEW, key).await, "", "it came after all");
    }
    b.stop().await;
    b.resume().await;
    assert_eq!(report(&b, NEW, &key).await, "", "it came after all");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_summary_is_gone_once_somebody_else_leads() {
    let (a, b, claude) = may_follow(Timing {
        start_silent: quick().start_silent * 3,
        ..follows()
    })
    .await;
    a.ask(offline("sa")).await.unwrap();
    let key = claude.key().await;
    claude.is_running(true);
    let (text, _hook) = fetch(&b, NEW, &key).await;
    assert!(!text.is_empty());
    a.until("the new one", leads("lead@beta")).await;
    // The old one is back and has nothing to do, and the new one ends.
    a.ask(turn("sa", false)).await.unwrap();
    b.ask(offline(NEW)).await.unwrap();
    b.until("the next one", leads("one@alpha")).await;
    // It is about a time long ago by then.
    assert_eq!(fetch(&b, NEW, &key).await.0, "");
}
