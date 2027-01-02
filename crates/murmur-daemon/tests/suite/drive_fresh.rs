//! A new conversation for an agent, which stays the same agent, and what its Claude says of
//! the plan. The plugin in its Claude is a client of this test.

use murmur_proto::{
    AccountKind, AccountTold, DriveAsk, DriveOrder, DriveReply, FreshAsk, LivePart, LiveParts,
    McpState, NoPlan, PlanWindow, Request, RunState, Told,
};

use super::drive::{Plugin, drive, failed, state, until_run};
use crate::common::{Machine, asking::turn, pair};

pub fn fresh(agent: &str, conversation: &str, words: &str, sure: bool) -> Request {
    Request::Drive(DriveAsk::Fresh {
        agent: agent.parse().unwrap(),
        fresh: FreshAsk {
            conversation: conversation.into(),
            words: words.into(),
            sure,
        },
    })
}

fn freshed(session: &str, id: &str, to: Option<&str>, why: &str) -> Request {
    Request::Drive(DriveAsk::Freshed {
        claude_session: session.into(),
        id: id.into(),
        to: to.map(Into::into),
        why: why.into(),
    })
}

/// Says yes, and returns the order that came to the Claude.
async fn order(machine: &Machine, plugin: &mut Plugin, words: &str) -> String {
    let now = state(machine, "one@alpha").await.conversation;
    let ask = fresh("one@alpha", &now, words, true);
    let DriveReply::Began { id } = drive(machine.ask(ask).await.unwrap()) else {
        panic!("it did not begin");
    };
    let wanted = DriveOrder::Fresh {
        id: id.clone(),
        words: words.into(),
    };
    assert_eq!(plugin.next().await, wanted);
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_conversation_keeps_the_agent() {
    let (a, _b) = pair().await;
    a.enable("session-1", "One").await;
    let lead = a.status().await.lead;
    let (mut plugin, _) = Plugin::listen(&a, "session-1").await;
    let before = state(&a, "one@alpha").await.conversation;
    // It asks first, and nothing goes to the agent.
    let DriveReply::Asks { lines, password } =
        drive(a.ask(fresh("one@alpha", &before, "", false)).await.unwrap())
    else {
        panic!("no question");
    };
    assert!(!password && lines.iter().any(|line| line.contains("keeps its name")));
    plugin.silence().await;

    let id = order(&a, &mut plugin, "Look at the tasks").await;
    // One is enough.
    let again = fresh("one@alpha", &before, "", true);
    assert_eq!(a.code(again).await, "drive.fresh_waits");
    a.ask(freshed("session-1", &id, None, "")).await.unwrap();
    until_run(&a, "one@alpha", &id, |one| *one == RunState::Works).await;
    a.ask(freshed("session-1", &id, Some("session-2"), ""))
        .await
        .unwrap();
    until_run(&a, "one@alpha", &id, |one| {
        matches!(one, RunState::Done { .. })
    })
    .await;
    let now = state(&a, "one@alpha").await;
    assert_ne!(now.conversation, before);
    assert_eq!(a.status().await.lead, lead);
    // The old one is no agent any more, and the new one is.
    assert_eq!(a.code(turn("session-1", true)).await, "agent.not_enabled");
    a.ask(turn("session-2", true)).await.unwrap();
    let (mut plugin, _) = Plugin::listen(&a, "session-2").await;
    plugin.silence().await;
}

/// Only an order of the Human takes an agent along, once, and only from its own Claude.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_takes_an_agent_along_without_an_order() {
    let (a, _b) = pair().await;
    a.enable("session-1", "One").await;
    a.enable("session-2", "Two").await;
    let (mut plugin, _) = Plugin::listen(&a, "session-1").await;
    let gone = "drive.fresh_gone";
    let moved = |session: &str, id: &str, to| freshed(session, id, Some(to), "");
    assert_eq!(a.code(moved("session-1", "x", "session-9")).await, gone);

    let id = order(&a, &mut plugin, "").await;
    // It did not say that it begins.
    assert_eq!(a.code(moved("session-1", &id, "session-9")).await, gone);
    // Another agent has the ID.
    let other = freshed("session-2", &id, None, "");
    assert_eq!(a.code(other).await, gone);
    let stranger = freshed("stranger", &id, None, "");
    assert_eq!(a.code(stranger).await, "agent.not_enabled");
    a.ask(freshed("session-1", &id, None, "")).await.unwrap();
    for to in ["session-2", "session-1", "--resume", "", "a b c d e f"] {
        assert_eq!(a.code(moved("session-1", &id, to)).await, gone, "{to}");
    }
    a.ask(moved("session-1", &id, "session-9")).await.unwrap();
    assert!(a.ask(moved("session-9", &id, "session-10")).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_order_ends_with_its_claude_or_with_a_reason() {
    let (a, _b) = pair().await;
    a.enable("session-1", "One").await;
    let (mut plugin, _) = Plugin::listen(&a, "session-1").await;
    let id = order(&a, &mut plugin, "").await;
    let why = freshed("session-1", &id, None, "A dialog is open");
    a.ask(why).await.unwrap();
    until_run(&a, "one@alpha", &id, failed("drive.failed")).await;

    let id = order(&a, &mut plugin, "").await;
    drop(plugin);
    until_run(&a, "one@alpha", &id, failed("drive.lost")).await;
    let late = freshed("session-1", &id, None, "");
    assert_eq!(a.code(late).await, "drive.fresh_gone");
    let now = state(&a, "one@alpha").await.conversation;
    let closed = fresh("one@alpha", &now, "", true);
    assert_eq!(a.code(closed).await, "drive.not_there");
    let stale = fresh("one@alpha", "another", "", true);
    assert_eq!(a.code(stale).await, "drive.moved");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_plan_is_known_without_the_account() {
    let (a, _b) = pair().await;
    a.enable("session-1", "One").await;
    let who = "one@alpha".parse().unwrap();
    assert_eq!(a.status().await.plan_of(&who), Err(NoPlan::TooOld));
    let (_plugin, _) = Plugin::listen(&a, "session-1").await;
    let told = Told {
        plan: Some(vec![PlanWindow {
            kind: "five_hour".into(),
            percent: 41,
            resets: None,
        }]),
        account: Some(AccountTold {
            kind: "claude.ai".into(),
            id: "account-of-ann".into(),
            answered: None,
        }),
        parts: Some(LiveParts {
            version: "2.1.358".into(),
            servers: vec![LivePart {
                name: "db".into(),
                scope: "user".into(),
                state: "needs-auth".into(),
            }],
            ..LiveParts::default()
        }),
        ..Told::default()
    };
    a.ask(Request::Drive(DriveAsk::Tell {
        claude_session: "session-1".into(),
        told,
    }))
    .await
    .unwrap();
    let status = a
        .until("the plan", |status| status.plan_of(&who).is_ok())
        .await;
    let plan = status.plan_of(&who).unwrap();
    assert_eq!(plan.windows[0].percent, 41);
    assert!(plan.at > 0 && !plan.mark.is_empty());
    let text = serde_json::to_string(&status).unwrap();
    assert!(!text.contains("account-of-ann"));
    let about = state(&a, "one@alpha").await.about.unwrap();
    assert_eq!(about.account, AccountKind::Plan);
    assert_eq!(about.version, "2.1.358");
    assert_eq!(about.servers, [("db".to_owned(), McpState::NeedsAuth)]);
}
