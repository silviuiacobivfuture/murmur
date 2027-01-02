//! Whether new agents get a window: for all machines, for one, and for one start.

use murmur_proto::*;

use super::start_agent::{Desktop, begin, named, new, until};
use crate::common::{claude::*, *};

fn windows(shown: Option<bool>, everywhere: bool) -> Request {
    Request::Defaults(DefaultsAsk::Windows { shown, everywhere })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_choice_of_the_human_decides_how_an_agent_starts() {
    let (a, b, claude) = leaderless().await;
    let _desktop = Desktop::new(&b, Some("kitty")).await;
    // Chosen on one machine for all of them, and the other one hears of it.
    human(&a, windows(Some(false), true)).await.unwrap();
    b.until("the choice", |status| !status.start_windows.all)
        .await;
    let id = begin(&a, new(named("api"))).await;
    claude.key().await;
    let running = until(&a, &id, |one| one.step == StartStep::Running).await;
    assert!(!running.window);
    // It was meant so, and is no way out.
    assert!(running.hint.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn one_machine_can_differ_and_one_start_too() {
    let (a, b, _claude) = leaderless().await;
    let mut desktop = Desktop::new(&b, Some("kitty")).await;
    human(&b, windows(Some(false), false)).await.unwrap();
    let own = b.status().await.start_windows;
    assert_eq!((own.all, own.own), (true, Some(false)));
    assert_eq!(a.status().await.start_windows.own, None);
    let one = NewAgent {
        window: Some(true),
        ..named("api")
    };
    begin(&a, new(one)).await;
    desktop.opens(&b, false, None).await;
    human(&b, windows(None, false)).await.unwrap();
    assert_eq!(b.status().await.start_windows.own, None);
}
