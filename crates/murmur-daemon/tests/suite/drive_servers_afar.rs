//! The same for an agent of another machine, which decides itself what it takes.

use murmur_proto::{ClaudeChange, ControlAsk, DriveReply, Request};

use super::{
    control::{on_beta, open, wanted},
    drive::drive,
    drive_servers::{KEY, Shop, change, parts, put, remove, request},
};
use crate::common::{Machine, PASSWORD};

const WHO: &str = "one@beta";

/// The other machine started again for the stand-in of Claude Code.
async fn until_known(a: &Machine) {
    a.until("the agent", |status| {
        let mut all = status.machines.iter();
        all.any(|one| one.online && !one.agents.is_empty())
    })
    .await;
}

fn yes(wish: ClaudeChange, password: Option<&str>) -> Request {
    change(WHO, wish, Some(password))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_of_another_machine_needs_the_password_there() {
    let (a, mut b, mut human) = open().await;
    let shop = Shop::open(&mut b, "s1").await;
    until_known(&a).await;
    let found = request(&mut human, parts(WHO)).await.unwrap();
    let DriveReply::Parts(found) = drive(found) else {
        panic!("no list");
    };
    assert!(found.servers.iter().any(|one| one.name == "db"));
    assert!(!format!("{found:?}").contains(KEY));

    let asked = request(&mut human, change(WHO, put("new", false), None)).await;
    assert!(matches!(
        drive(asked.unwrap()),
        DriveReply::Asks { password: true, .. }
    ));
    // The PIN alone shows too little, also if a changed murmur here leaves out the rest.
    let refused = request(&mut human, yes(put("new", false), None)).await;
    assert_eq!(refused.unwrap_err(), "parts.password");
    let hidden = on_beta(yes(put("new", false), Some(PASSWORD)));
    assert_eq!(
        request(&mut human, hidden).await.unwrap_err(),
        "parts.password"
    );
    assert!(
        request(&mut human, yes(put("new", false), Some("wrong")))
            .await
            .is_err()
    );
    assert!(shop.claude.calls("mcp").is_empty());

    request(&mut human, yes(put("new", false), Some(PASSWORD)))
        .await
        .unwrap();
    assert_eq!(shop.claude.calls("mcp"), ["mcp add-json new - -s user"]);
    request(&mut human, yes(remove("db"), None)).await.unwrap();
    assert_eq!(shop.claude.calls("mcp remove").len(), 1);
}

/// The agent in the order has to be one of the machine that gets it.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_for_another_machine_changes_nothing_here() {
    let (_a, mut b, mut human) = open().await;
    let shop = Shop::open(&mut b, "s1").await;
    let order = change("one@alpha", remove("db"), Some(None));
    assert!(request(&mut human, on_beta(order)).await.is_err());
    assert!(shop.claude.calls("mcp").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_takes_no_changes_shows_nothing() {
    let (a, mut b, mut human) = open().await;
    let shop = Shop::open(&mut b, "s1").await;
    until_known(&a).await;
    let forbid = Request::Control(ControlAsk::Allow {
        machine: super::control::beta(),
        allowed: false,
        before: None,
        password: None,
    });
    human.request(&forbid).await.unwrap();
    for ask in [
        parts(WHO),
        yes(put("new", false), Some(PASSWORD)),
        wanted(yes(remove("db"), None), None, true, Some(PASSWORD)),
    ] {
        assert_eq!(
            request(&mut human, ask).await.unwrap_err(),
            "control.not_allowed"
        );
    }
    assert!(shop.claude.calls("mcp").is_empty());
}
